use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gettextrs::gettext;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use pigoune_core::LibraryError;

use crate::drag_content::{path_list, uri_list};
use crate::window::PigouneWindow;
use crate::{drag_export, host_path};

const ADDRESSES: &str = "text/uri-list";
const PATHS: &str = "text/plain;charset=utf-8";
const PORTAL_PREFIX: &str = "application/vnd.portal.";
const PORTAL_PATIENCE: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default, PartialEq, Eq, glib::Boxed)]
#[boxed_type(name = "PigouneFilesKeptInside")]
pub struct FilesKeptInside(pub Vec<PathBuf>);

type TruePath = fn(&Path) -> Option<PathBuf>;
type Tell = fn(&str);

struct Handed {
    copies: Vec<PathBuf>,
    private_root: PathBuf,
    true_path: TruePath,
    tell: Tell,
    told: AtomicBool,
    private_copies: Mutex<Vec<PathBuf>>,
    addresses: Mutex<Option<Vec<PathBuf>>>,
}

fn held<Content>(content: &Mutex<Content>) -> MutexGuard<'_, Content> {
    content.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Handed {
    fn true_addresses(&self) -> Vec<PathBuf> {
        held(&self.addresses)
            .get_or_insert_with(|| true_paths(&self.copies, self.true_path))
            .clone()
    }

    fn copies_for_the_portal(&self) -> Result<Vec<PathBuf>, LibraryError> {
        let mut ready = held(&self.private_copies);
        if ready.is_empty() || !ready.iter().all(|copy| copy.is_file()) {
            *ready = pigoune_core::private_copies(
                &self.private_root,
                &self.copies,
                &drag_export::volume_space,
            )?;
        }
        Ok(ready.clone())
    }

    fn tell_once(&self, text: &str) {
        if !self.told.swap(true, Ordering::Relaxed) {
            (self.tell)(text);
        }
    }
}

fn true_paths(copies: &[PathBuf], true_path: TruePath) -> Vec<PathBuf> {
    let Some(folder) = copies.first().and_then(|copy| copy.parent()) else {
        return copies.to_vec();
    };
    let Some(known) = true_path(folder) else {
        return copies.to_vec();
    };
    copies
        .iter()
        .map(|copy| {
            copy.strip_prefix(folder)
                .map_or_else(|_| copy.clone(), |name| known.join(name))
        })
        .collect()
}

fn portal_types() -> Vec<glib::GString> {
    gdk::ContentFormats::for_type(gdk::FileList::static_type())
        .union_serialize_mime_types()
        .mime_types()
        .into_iter()
        .filter(|mime_type| mime_type.starts_with(PORTAL_PREFIX))
        .collect()
}

mod imp {
    use std::cell::{Cell, OnceCell};
    use std::future::Future;
    use std::pin::Pin;

    use gtk::gdk::subclass::prelude::*;

    use super::{
        ADDRESSES, Arc, FilesKeptInside, Handed, PATHS, PORTAL_PREFIX, StaticType, ToValue, gdk,
        gio, glib, path_list, portal_types, uri_list, write_for_the_portal, write_true_paths,
    };

    #[derive(Default)]
    pub struct HandedFiles {
        pub(super) handed: OnceCell<Arc<Handed>>,
        pub(super) with_text: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for HandedFiles {
        const NAME: &'static str = "PigouneHandedFiles";
        type Type = super::HandedFiles;
        type ParentType = gdk::ContentProvider;
    }

    impl ObjectImpl for HandedFiles {}

    impl ContentProviderImpl for HandedFiles {
        fn formats(&self) -> gdk::ContentFormats {
            let mut formats =
                gdk::ContentFormats::builder().add_type(FilesKeptInside::static_type());
            for portal_type in portal_types() {
                formats = formats.add_mime_type(&portal_type);
            }
            formats = formats.add_mime_type(ADDRESSES);
            if self.with_text.get() {
                formats = formats.add_mime_type(PATHS);
            }
            formats.build()
        }

        fn value(&self, type_: glib::Type) -> Result<glib::Value, glib::Error> {
            match self.handed.get() {
                Some(handed) if type_ == FilesKeptInside::static_type() => {
                    Ok(FilesKeptInside(handed.copies.clone()).to_value())
                }
                _ => self.parent_value(type_),
            }
        }

        fn write_mime_type_future(
            &self,
            mime_type: &str,
            stream: &gio::OutputStream,
            io_priority: glib::Priority,
        ) -> Pin<Box<dyn Future<Output = Result<(), glib::Error>> + 'static>> {
            let Some(handed) = self.handed.get().cloned() else {
                return self.parent_write_mime_type_future(mime_type, stream, io_priority);
            };
            let to = stream.clone();
            match mime_type {
                ADDRESSES => Box::pin(write_true_paths(handed, uri_list, to, io_priority)),
                PATHS => Box::pin(write_true_paths(handed, path_list, to, io_priority)),
                portal if portal.starts_with(PORTAL_PREFIX) => {
                    let portal = portal.to_owned();
                    Box::pin(write_for_the_portal(handed, portal, to, io_priority))
                }
                _ => self.parent_write_mime_type_future(mime_type, stream, io_priority),
            }
        }
    }
}

glib::wrapper! {
    pub struct HandedFiles(ObjectSubclass<imp::HandedFiles>)
        @extends gdk::ContentProvider;
}

impl HandedFiles {
    pub fn of(copies: &[PathBuf]) -> Self {
        Self::with(copies, private_root(), host_path::true_path, tell_in_window)
    }

    pub fn with_their_paths_as_text(self) -> Self {
        self.imp().with_text.set(true);
        self
    }

    fn with(copies: &[PathBuf], private_root: PathBuf, true_path: TruePath, tell: Tell) -> Self {
        let provider: Self = glib::Object::new();
        let handed = Handed {
            copies: copies.to_vec(),
            private_root,
            true_path,
            tell,
            told: AtomicBool::new(false),
            private_copies: Mutex::default(),
            addresses: Mutex::default(),
        };
        let _ = provider.imp().handed.set(Arc::new(handed));
        provider
    }
}

pub fn forget_old_copies() {
    gio::spawn_blocking(|| pigoune_core::forget_exports(&private_root()));
}

fn private_root() -> PathBuf {
    glib::user_cache_dir().join("pigoune").join("handed-files")
}

fn tell_in_window(text: &str) {
    let window = gio::Application::default()
        .and_downcast::<gtk::Application>()
        .and_then(|application| application.active_window())
        .and_downcast::<PigouneWindow>();
    if let Some(window) = window {
        window.show_toast(text);
    }
}

fn failure_text(error: &LibraryError) -> String {
    match error {
        LibraryError::StorageFull | LibraryError::TooManyCopies => drag_export::no_room_text(error),
        _ => refusal_text(),
    }
}

fn refusal_text() -> String {
    gettext("These files could not be given to the other application. Export them instead")
}

async fn write_true_paths(
    handed: Arc<Handed>,
    written_as: fn(&[PathBuf]) -> glib::Bytes,
    stream: gio::OutputStream,
    priority: glib::Priority,
) -> Result<(), glib::Error> {
    let text = gio::spawn_blocking(move || written_as(&handed.true_addresses()))
        .await
        .map_err(|_| stopped())?;
    let (_, _, interrupted) = stream
        .write_all_future(text, priority)
        .await
        .map_err(|(_, error)| error)?;
    interrupted.map_or(Ok(()), Err)
}

async fn write_for_the_portal(
    handed: Arc<Handed>,
    portal_type: String,
    stream: gio::OutputStream,
    priority: glib::Priority,
) -> Result<(), glib::Error> {
    let source = Arc::clone(&handed);
    let copies = gio::spawn_blocking(move || source.copies_for_the_portal())
        .await
        .map_err(|_| stopped())?
        .map_err(|error| {
            handed.tell_once(&failure_text(&error));
            glib::Error::new(gio::IOErrorEnum::Failed, &error.to_string())
        })?;
    let files: Vec<gio::File> = copies.iter().map(gio::File::for_path).collect();
    let list = gdk::FileList::from_array(&files).to_value();
    let handing = gdk::content_serialize_future(&stream, &portal_type, &list, priority);
    accepted_within(PORTAL_PATIENCE, &handed, handing).await
}

async fn accepted_within(
    limit: Duration,
    handed: &Handed,
    handing: impl Future<Output = Result<(), glib::Error>>,
) -> Result<(), glib::Error> {
    let accepted = glib::future_with_timeout(limit, handing)
        .await
        .unwrap_or_else(|_| Err(silent_portal()));
    if let Err(error) = &accepted
        && !left_by_the_receiver(error)
    {
        handed.tell_once(&refusal_text());
    }
    accepted
}

fn silent_portal() -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::TimedOut, "the portal does not answer")
}

fn left_by_the_receiver(error: &glib::Error) -> bool {
    [
        gio::IOErrorEnum::BrokenPipe,
        gio::IOErrorEnum::Closed,
        gio::IOErrorEnum::Cancelled,
    ]
    .into_iter()
    .any(|kind| error.matches(kind))
}

fn stopped() -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::Failed, "the copy stopped")
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use gtk::gdk::subclass::prelude::*;
    use gtk::prelude::*;
    use gtk::{gdk, gio, glib};

    use super::{ADDRESSES, FilesKeptInside, HandedFiles, PATHS, portal_types};

    const FILE_TRANSFER: &str = "application/vnd.portal.filetransfer";
    const AWKWARD_NAMES: [&str; 3] = [
        "été n°1 #50% l'image.png",
        "two  spaces & more?.svg",
        "no extension",
    ];
    const SLOW_PORTAL: Duration = Duration::from_millis(400);

    thread_local! {
        static TOLD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    static QUESTIONS: AtomicUsize = AtomicUsize::new(0);

    struct Rig {
        folder: PathBuf,
        copies: Vec<PathBuf>,
    }

    impl Rig {
        fn new(label: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("pigoune-handed-{label}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            let operation = folder.join("library/cache/export/operation");
            fs::create_dir_all(&operation).expect("a folder");
            let copies = AWKWARD_NAMES
                .iter()
                .map(|name| {
                    let copy = operation.join(name);
                    fs::write(&copy, format!("the content of {name}")).expect("written");
                    copy
                })
                .collect();
            Self { folder, copies }
        }

        fn private_root(&self) -> PathBuf {
            self.folder.join("private")
        }

        fn offer(&self, true_path: super::TruePath) -> HandedFiles {
            HandedFiles::with(&self.copies, self.private_root(), true_path, |text| {
                TOLD.with_borrow_mut(|told| told.push(text.to_owned()));
            })
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    fn on_the_host(folder: &Path) -> Option<PathBuf> {
        folder
            .is_dir()
            .then(|| PathBuf::from("/srv/Mes images/Été.pigoune/cache"))
    }

    fn without_an_answer(_: &Path) -> Option<PathBuf> {
        None
    }

    fn after_a_while(_: &Path) -> Option<PathBuf> {
        std::thread::sleep(SLOW_PORTAL);
        None
    }

    fn counted(folder: &Path) -> Option<PathBuf> {
        QUESTIONS.fetch_add(1, Ordering::Relaxed);
        folder.is_dir().then(|| folder.to_path_buf())
    }

    fn in_a_context<Answer>(work: impl Future<Output = Answer>) -> Answer {
        let context = glib::MainContext::new();
        context
            .with_thread_default(|| context.block_on(work))
            .expect("a context")
    }

    async fn given(offer: &HandedFiles, mime_type: &str) -> Result<Vec<u8>, glib::Error> {
        let stream = gio::MemoryOutputStream::new_resizable();
        offer
            .imp()
            .write_mime_type_future(mime_type, stream.upcast_ref(), glib::Priority::DEFAULT)
            .await?;
        stream.close(gio::Cancellable::NONE)?;
        Ok(stream.steal_as_bytes().to_vec())
    }

    fn text_of(offer: &HandedFiles, mime_type: &str) -> String {
        let bytes = in_a_context(given(offer, mime_type)).expect("given");
        String::from_utf8(bytes).expect("a text")
    }

    #[test]
    fn the_offer_holds_the_portal_types_then_the_addresses_and_nothing_else() {
        let rig = Rig::new("formats");
        let mut expected: Vec<String> = portal_types().iter().map(ToString::to_string).collect();
        expected.push(ADDRESSES.to_owned());
        let named = |offer: &HandedFiles| -> Vec<String> {
            let formats = offer.formats();
            assert_eq!(formats.types().as_ref(), [FilesKeptInside::static_type()]);
            assert!(!formats.contains_type(gdk::FileList::static_type()));
            formats
                .mime_types()
                .iter()
                .map(ToString::to_string)
                .collect()
        };

        assert_eq!(named(&rig.offer(on_the_host)), expected);
        expected.push(PATHS.to_owned());
        assert_eq!(
            named(&rig.offer(on_the_host).with_their_paths_as_text()),
            expected
        );
    }

    #[test]
    fn the_addresses_are_the_true_ones_with_every_awkward_name_escaped() {
        let rig = Rig::new("addresses");
        let offer = rig.offer(on_the_host).with_their_paths_as_text();
        let folder = "file:///srv/Mes%20images/%C3%89t%C3%A9.pigoune/cache";
        assert_eq!(
            text_of(&offer, ADDRESSES),
            format!(
                "{folder}/%C3%A9t%C3%A9%20n%C2%B01%20%2350%25%20l'image.png\r\n\
                 {folder}/two%20%20spaces%20&%20more%3F.svg\r\n\
                 {folder}/no%20extension\r\n"
            )
        );
        let paths = AWKWARD_NAMES
            .map(|name| format!("/srv/Mes images/Été.pigoune/cache/{name}"))
            .join("\n");
        assert_eq!(text_of(&offer, PATHS), paths);
        assert!(!rig.private_root().exists(), "nobody asked for a copy");
    }

    #[test]
    fn a_portal_that_does_not_know_leaves_the_address_as_it_was() {
        let rig = Rig::new("unknown");
        assert_eq!(
            text_of(&rig.offer(without_an_answer), ADDRESSES).as_bytes(),
            crate::drag_content::uri_list(&rig.copies).as_ref()
        );
    }

    #[test]
    fn the_portal_is_asked_once_for_the_whole_selection() {
        let rig = Rig::new("once");
        let offer = rig.offer(counted);
        assert_eq!(text_of(&offer, ADDRESSES), text_of(&offer, ADDRESSES));
        assert_eq!(QUESTIONS.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_silent_portal_never_holds_the_interface() {
        let rig = Rig::new("silent");
        let offer = rig.offer(after_a_while);
        let longest_hold = in_a_context(async {
            let mut writing = std::pin::pin!(given(&offer, ADDRESSES));
            let mut longest = Duration::ZERO;
            loop {
                let before = std::time::Instant::now();
                let polled = polled_once(writing.as_mut()).await;
                longest = longest.max(before.elapsed());
                if let Some(answer) = polled {
                    answer.expect("the address is given all the same");
                    return longest;
                }
                glib::timeout_future(Duration::from_millis(5)).await;
            }
        });
        assert!(longest_hold < SLOW_PORTAL / 2, "held for {longest_hold:?}");
    }

    async fn polled_once<Work: Future>(mut work: std::pin::Pin<&mut Work>) -> Option<Work::Output> {
        std::future::poll_fn(|context| {
            std::task::Poll::Ready(match work.as_mut().poll(context) {
                std::task::Poll::Ready(output) => Some(output),
                std::task::Poll::Pending => None,
            })
        })
        .await
    }

    #[test]
    fn the_private_copies_are_made_once_with_their_names_and_can_be_taken_away() {
        let rig = Rig::new("private");
        let offer = rig.offer(on_the_host);
        let handed = offer.imp().handed.get().expect("set");
        let first = handed.copies_for_the_portal().expect("copied");
        assert_eq!(first, handed.copies_for_the_portal().expect("kept"));
        for (copy, name) in first.iter().zip(AWKWARD_NAMES) {
            assert!(copy.starts_with(rig.private_root()));
            assert_eq!(copy.file_name().and_then(|name| name.to_str()), Some(name));
            assert_eq!(
                fs::read_to_string(copy).expect("read"),
                format!("the content of {name}")
            );
        }

        fs::rename(&first[0], rig.folder.join("moved away")).expect("the receiver moves it");
        fs::write(&first[1], "changed by the receiver").expect("written");

        for (copy, name) in rig.copies.iter().zip(AWKWARD_NAMES) {
            assert_eq!(
                fs::read_to_string(copy).expect("still there"),
                format!("the content of {name}")
            );
        }
        let again = handed.copies_for_the_portal().expect("copied again");
        assert!(again.iter().all(|copy| copy.is_file()));
        assert_ne!(first, again);
    }

    #[test]
    fn a_missing_file_is_told_once_and_leaves_nothing_behind() {
        let rig = Rig::new("missing");
        fs::remove_file(&rig.copies[1]).expect("removed");
        let offer = rig.offer(on_the_host);
        for _ in 0..2 {
            assert!(in_a_context(given(&offer, FILE_TRANSFER)).is_err());
        }
        assert_eq!(TOLD.with_borrow(Vec::clone), [super::refusal_text()]);
        let left = fs::read_dir(rig.private_root().join("cache/export"))
            .expect("the folder")
            .count();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_portal_that_refuses_or_stays_silent_is_told_but_a_receiver_that_leaves_is_not() {
        let rig = Rig::new("refused");
        let outcome = |answer: Option<gio::IOErrorEnum>| {
            let offer = rig.offer(on_the_host);
            let handed = offer.imp().handed.get().expect("set");
            TOLD.take();
            let handing = async move {
                match answer {
                    Some(kind) => Err(glib::Error::new(kind, "no")),
                    None => std::future::pending().await,
                }
            };
            let patience = Duration::from_millis(50);
            assert!(in_a_context(super::accepted_within(patience, handed, handing)).is_err());
            TOLD.take()
        };

        assert_eq!(outcome(None), [super::refusal_text()]);
        assert_eq!(
            outcome(Some(gio::IOErrorEnum::Failed)),
            [super::refusal_text()]
        );
        assert!(outcome(Some(gio::IOErrorEnum::BrokenPipe)).is_empty());
    }

    #[test]
    fn pigoune_itself_keeps_the_files_it_can_read() {
        let rig = Rig::new("inside");
        let value = rig
            .offer(on_the_host)
            .value(FilesKeptInside::static_type())
            .expect("a value");
        assert_eq!(value.get::<FilesKeptInside>().expect("files").0, rig.copies);
    }
}
