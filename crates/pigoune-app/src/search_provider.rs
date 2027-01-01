use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::{
    Asset, AssetFilter, AssetId, AssetView, Library, QueryWord, RgbaImage, query_groups,
};

use crate::config::APP_ID;
use crate::settings;
use crate::shown_thumbnail::ShownThumbnail;
use crate::thumbnails::fit_within;
use crate::window::PigouneWindow;

const BUS_NAME_SUFFIX: &str = "SearchProvider";
const INTERFACE_NAME: &str = "org.gnome.Shell.SearchProvider2";
const RESULT_LIMIT: usize = 20;
const INACTIVITY_TIMEOUT_MS: u32 = 30_000;
const KEPT_BETWEEN_REQUESTS: Duration = Duration::from_secs(5);
const RESULT_ICON_PIXELS: u32 = 96;
const BITS_PER_SAMPLE: i32 = 8;
const RGBA_CHANNELS: i32 = 4;
const INTERFACE_XML: &str = r#"
<node>
  <interface name="org.gnome.Shell.SearchProvider2">
    <method name="GetInitialResultSet">
      <arg type="as" name="terms" direction="in"/>
      <arg type="as" name="results" direction="out"/>
    </method>
    <method name="GetSubsearchResultSet">
      <arg type="as" name="previous_results" direction="in"/>
      <arg type="as" name="terms" direction="in"/>
      <arg type="as" name="results" direction="out"/>
    </method>
    <method name="GetResultMetas">
      <arg type="as" name="identifiers" direction="in"/>
      <arg type="aa{sv}" name="metas" direction="out"/>
    </method>
    <method name="ActivateResult">
      <arg type="s" name="identifier" direction="in"/>
      <arg type="as" name="terms" direction="in"/>
      <arg type="u" name="timestamp" direction="in"/>
    </method>
    <method name="LaunchSearch">
      <arg type="as" name="terms" direction="in"/>
      <arg type="u" name="timestamp" direction="in"/>
    </method>
  </interface>
</node>"#;

pub fn install(application: &adw::Application) {
    application.set_inactivity_timeout(INACTIVITY_TIMEOUT_MS);
    let Ok(connection) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let Some(interface) = interface_info() else {
        return;
    };
    let application = application.clone();
    let object_path = object_path();
    let registration = connection
        .register_object(&object_path, &interface)
        .method_call(move |_, _, _, _, method, parameters, invocation| {
            answer(&application, method, &parameters, invocation);
        })
        .build();
    match registration {
        Ok(_) => own_bus_name(&connection),
        Err(error) => glib::g_warning!(APP_ID, "Search provider not registered: {error}"),
    }
}

fn own_bus_name(connection: &gio::DBusConnection) {
    let allow_waiting_for_the_name = gio::BusNameOwnerFlags::NONE.bits();
    connection.call(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(
            &(
                format!("{APP_ID}.{BUS_NAME_SUFFIX}"),
                allow_waiting_for_the_name,
            )
                .to_variant(),
        ),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
        |answer| {
            if let Err(error) = answer {
                glib::g_warning!(APP_ID, "Search provider not reachable: {error}");
            }
        },
    );
}

fn object_path() -> String {
    format!("/{}/{BUS_NAME_SUFFIX}", APP_ID.replace('.', "/"))
}

fn interface_info() -> Option<gio::DBusInterfaceInfo> {
    gio::DBusNodeInfo::for_xml(INTERFACE_XML)
        .ok()?
        .lookup_interface(INTERFACE_NAME)
}

fn answer(
    application: &adw::Application,
    method: &str,
    parameters: &glib::Variant,
    invocation: gio::DBusMethodInvocation,
) {
    let _postpones_the_inactivity_timeout = application.hold();
    match method {
        "GetInitialResultSet" => {
            let (terms,) = parameters.get::<(Vec<String>,)>().unwrap_or_default();
            reply_with_identifiers(invocation, &terms);
        }
        "GetSubsearchResultSet" => {
            let (_, terms) = parameters
                .get::<(Vec<String>, Vec<String>)>()
                .unwrap_or_default();
            reply_with_identifiers(invocation, &terms);
        }
        "GetResultMetas" => {
            let (identifiers,) = parameters.get::<(Vec<String>,)>().unwrap_or_default();
            let hold = application.hold();
            glib::spawn_future_local(async move {
                let metas = result_metas(&identifiers).await;
                invocation.return_value(Some(&(metas,).to_variant()));
                drop(hold);
            });
        }
        "ActivateResult" => {
            let (identifier, _, _) = parameters
                .get::<(String, Vec<String>, u32)>()
                .unwrap_or_default();
            reveal_in_window(application, AssetId::parse(&identifier).map(Reveal::Asset));
            invocation.return_value(None);
        }
        _ => {
            let (terms, _) = parameters.get::<(Vec<String>, u32)>().unwrap_or_default();
            reveal_in_window(application, Some(Reveal::Search(terms.join(" "))));
            invocation.return_value(None);
        }
    }
}

fn reveal_in_window(application: &adw::Application, reveal: Option<Reveal>) {
    application.activate();
    let window = application.active_window().and_downcast::<PigouneWindow>();
    if let (Some(window), Some(reveal)) = (window, reveal) {
        window.reveal(reveal);
    }
}

fn reply_with_identifiers(invocation: gio::DBusMethodInvocation, terms: &[String]) {
    let identifiers: Vec<String> = found_assets(terms)
        .iter()
        .take(RESULT_LIMIT)
        .map(|asset| asset.id.to_string())
        .collect();
    invocation.return_value(Some(&(identifiers,).to_variant()));
}

#[derive(Debug)]
pub enum Reveal {
    Asset(AssetId),
    Search(String),
}

struct ResultFacts {
    identifier: String,
    name: String,
    thumbnail: Option<ShownThumbnail>,
}

async fn result_metas(identifiers: &[String]) -> Vec<HashMap<String, glib::Variant>> {
    let mut metas = Vec::new();
    for facts in result_facts(identifiers) {
        metas.push(meta_of(facts).await);
    }
    metas
}

async fn meta_of(facts: ResultFacts) -> HashMap<String, glib::Variant> {
    let mut meta = HashMap::from([
        ("id".to_owned(), facts.identifier.to_variant()),
        ("name".to_owned(), facts.name.to_variant()),
    ]);
    let texture = match facts.thumbnail {
        Some(thumbnail) => thumbnail.texture().await,
        None => None,
    };
    match texture.and_then(|texture| icon_data(&texture)) {
        Some(icon) => meta.insert("icon-data".to_owned(), icon),
        None => meta.insert("gicon".to_owned(), APP_ID.to_variant()),
    };
    meta
}

fn icon_data(texture: &gdk::Texture) -> Option<glib::Variant> {
    let mut downloader = gdk::TextureDownloader::new(texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let (width, height) = (texture.width(), texture.height());
    let row_length = usize::try_from(width).ok()? * usize::try_from(RGBA_CHANNELS).ok()?;
    let tight = bytes
        .chunks(stride)
        .flat_map(|row| &row[..row_length])
        .copied()
        .collect();
    let image = RgbaImage::new(
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        tight,
    )?;
    let (width, height) = fit_within(image.width(), image.height(), RESULT_ICON_PIXELS);
    let image = image.shrunk_to(width, height);
    let (width, height) = (
        i32::try_from(image.width()).ok()?,
        i32::try_from(image.height()).ok()?,
    );
    Some(
        (
            width,
            height,
            width * RGBA_CHANNELS,
            true,
            BITS_PER_SAMPLE,
            RGBA_CHANNELS,
            image.into_pixels(),
        )
            .to_variant(),
    )
}

fn result_facts(identifiers: &[String]) -> Vec<ResultFacts> {
    with_library(|library| {
        identifiers
            .iter()
            .filter_map(|identifier| facts_of(library, identifier))
            .collect()
    })
    .unwrap_or_default()
}

fn facts_of(library: &Library, identifier: &str) -> Option<ResultFacts> {
    let id = AssetId::parse(identifier)?;
    let asset = library.asset(id).ok()??;
    Some(ResultFacts {
        identifier: identifier.to_owned(),
        thumbnail: ShownThumbnail::of(library, &asset),
        name: asset.display_name,
    })
}

fn found_assets(terms: &[String]) -> Vec<Asset> {
    let query = terms.join(" ");
    let asks_for_something = query_groups(&query)
        .iter()
        .flatten()
        .any(|word| !QueryWord::of(word).excluded);
    if !asks_for_something {
        return Vec::new();
    }
    let filter = AssetFilter::text(&query);
    with_library(|library| {
        library
            .find_assets_in(AssetView::All, &filter)
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

fn with_library<T>(work: impl FnOnce(&Library) -> T) -> Option<T> {
    let application = gio::Application::default()?;
    if let Some(window) = application
        .downcast_ref::<gtk::Application>()?
        .active_window()
    {
        return window
            .downcast_ref::<PigouneWindow>()?
            .with_open_library(work);
    }
    let settings = settings::load();
    let path = settings.string(settings::LAST_LIBRARY_PATH);
    if path.is_empty() {
        return None;
    }
    with_kept_library(
        Path::new(path.as_str()),
        settings.boolean(settings::READ_IMAGE_TEXT),
        work,
    )
}

struct KeptLibrary {
    path: PathBuf,
    library: Library,
}

thread_local! {
    static KEPT_LIBRARY: RefCell<Option<KeptLibrary>> = const { RefCell::new(None) };
    static REQUESTS: Cell<u32> = const { Cell::new(0) };
}

pub fn close_kept_library() {
    KEPT_LIBRARY.take();
}

pub(crate) fn with_kept_library<T>(
    path: &Path,
    searches_image_text: bool,
    work: impl FnOnce(&Library) -> T,
) -> Option<T> {
    let kept = KEPT_LIBRARY
        .take()
        .filter(|kept| kept.path == path && path.is_dir());
    let mut library = match kept {
        Some(kept) => kept.library,
        None => Library::open_without_repair(path).ok()?,
    };
    library.set_image_text_search(searches_image_text);
    let outcome = work(&library);
    KEPT_LIBRARY.set(Some(KeptLibrary {
        path: path.to_path_buf(),
        library,
    }));
    close_when_requests_stop();
    Some(outcome)
}

fn close_when_requests_stop() {
    let request = REQUESTS.get().wrapping_add(1);
    REQUESTS.set(request);
    glib::timeout_add_local_once(KEPT_BETWEEN_REQUESTS, move || {
        if REQUESTS.get() == request {
            close_kept_library();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::rc::Rc;

    fn connected_pair() -> (gio::DBusConnection, gio::DBusConnection) {
        let (near, far) = UnixStream::pair().expect("a pair of sockets");
        let stream = |end: UnixStream| {
            let socket = gio::Socket::from_fd(end.into()).expect("a socket");
            socket.connection_factory_create_connection()
        };
        let serving = std::thread::spawn(move || {
            gio::DBusConnection::new_sync(
                &stream(far),
                Some(&gio::dbus_generate_guid()),
                gio::DBusConnectionFlags::AUTHENTICATION_SERVER,
                None,
                gio::Cancellable::NONE,
            )
            .expect("the far end")
        });
        let near = gio::DBusConnection::new_sync(
            &stream(near),
            None,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT,
            None,
            gio::Cancellable::NONE,
        )
        .expect("the near end");
        (near, serving.join().expect("the serving thread"))
    }

    #[test]
    fn the_icon_of_a_result_keeps_the_shape_of_its_image() {
        for (width, height, expected) in [(160, 256, (60, 96)), (256, 64, (96, 24))] {
            let pixels = vec![120_u8; usize::try_from(width * height * 4).expect("a size")];
            let texture = gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(pixels),
                usize::try_from(width * 4).expect("a stride"),
            );

            let icon = icon_data(texture.upcast_ref()).expect("an icon");

            let side = |index| icon.child_value(index).get::<i32>().expect("a side");
            assert_eq!((side(0), side(1)), expected);
        }
    }

    fn answer_like_a_bus(bus: &gio::DBusConnection) -> Rc<RefCell<Vec<String>>> {
        const BUS_XML: &str = r#"
<node>
  <interface name="org.freedesktop.DBus">
    <method name="RequestName">
      <arg type="s" direction="in"/>
      <arg type="u" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
  </interface>
</node>"#;
        const PRIMARY_OWNER: u32 = 1;
        let requested: Rc<RefCell<Vec<String>>> = Rc::default();
        let interface = gio::DBusNodeInfo::for_xml(BUS_XML)
            .expect("the description")
            .lookup_interface("org.freedesktop.DBus")
            .expect("the interface");
        let names = requested.clone();
        bus.register_object("/org/freedesktop/DBus", &interface)
            .method_call(move |_, _, _, _, _, parameters, invocation| {
                let (name, _) = parameters.get::<(String, u32)>().expect("a name");
                names.borrow_mut().push(name);
                invocation.return_value(Some(&(PRIMARY_OWNER,).to_variant()));
            })
            .build()
            .expect("registered");
        requested
    }

    fn run_for(context: &glib::MainContext, duration: Duration) {
        let deadline = std::time::Instant::now() + duration;
        while std::time::Instant::now() < deadline {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn losing_the_session_bus_does_not_stop_the_application_abruptly() {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| {
                let (connection, bus) = connected_pair();
                let requested = answer_like_a_bus(&bus);
                own_bus_name(&connection);
                run_for(&context, Duration::from_millis(200));
                assert_eq!(
                    requested.borrow().as_slice(),
                    [format!("{APP_ID}.{BUS_NAME_SUFFIX}")]
                );

                connection
                    .close_sync(gio::Cancellable::NONE)
                    .expect("closed");
                run_for(&context, Duration::from_millis(200));

                assert!(connection.is_closed());
            })
            .expect("a context of its own");
    }
}
