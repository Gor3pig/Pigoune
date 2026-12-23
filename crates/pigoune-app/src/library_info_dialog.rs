use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::{gio, glib};
use pigoune_core::{
    Asset, AssetId, ColorShare, ExportOutline, FormatShare, LibraryOverview, LibraryRecords,
    StorageUse, oldest_compatible_version,
};

use crate::asset_colors;
use crate::asset_facts;
use crate::chart_slices::ratio;
use crate::color_chips;
use crate::config::VERSION;
use crate::duplicates_page::DuplicateActions;
use crate::health_page::HealthActions;
use crate::host_path;
use crate::launch_failure;
use crate::thumbnails;
use crate::toasts;

use crate::chart_slices::{self, Measure, Slice};

const RESOURCES_COLOR: &str = "#3584e4";
const THUMBNAILS_COLOR: &str = "#9141ac";
const DATABASE_COLOR: &str = "#e66100";
const TRASH_COLOR: &str = "#c01c28";
const OTHER_FILES_COLOR: &str = "#9a9996";
const FREE_SPACE_COLOR: &str = "rgba(154, 153, 150, 0.25)";
const COUNT_TOGGLE: &str = "count";
const RECORD_THUMBNAIL_SIDE: i32 = 40;

type ShowCallback = Box<dyn Fn(AssetId)>;
type ClearCallback = Box<dyn Fn() -> Result<(), String>>;
type ExportCallback = Box<dyn Fn()>;
pub enum ImageTextProgress {
    Checking,
    NoReader,
    Read {
        done: u64,
        total: u64,
        is_paused: bool,
    },
}

pub struct AnalysisActions {
    pub backlog: Box<dyn Fn() -> (u64, u64)>,
    pub image_text: Box<dyn Fn() -> Option<ImageTextProgress>>,
    pub read_text_again: Box<dyn Fn() -> Result<(), String>>,
}

const CANCEL_RESPONSE: &str = "cancel";
const READ_AGAIN_RESPONSE: &str = "read-again";
const ANALYSIS_REFRESH_SECONDS: u32 = 2;

pub struct LibraryReport {
    pub name: String,
    pub root: PathBuf,
    pub overview: LibraryOverview,
    pub shares: Vec<FormatShare>,
    pub storage: StorageUse,
    pub records: LibraryRecords,
    pub record_thumbnails: HashMap<AssetId, PathBuf>,
    pub colors: Vec<ColorShare>,
    pub export_outline: ExportOutline,
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    use adw::subclass::prelude::*;
    use gtk::glib;
    use gtk::prelude::*;
    use pigoune_core::{AssetId, FormatShare, StorageUse};

    use crate::duplicates_page::PigouneDuplicatesPage;
    use crate::health_page::PigouneHealthPage;
    use crate::ring_chart::PigouneRingChart;
    use crate::stacked_bar::PigouneStackedBar;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(resource = "/io/github/gor3pig/Pigoune/ui/library-info-dialog.ui")]
    pub struct PigouneLibraryInfoDialog {
        #[template_child]
        pub toast_overlay: TemplateChild<adw::ToastOverlay>,
        #[template_child]
        pub name_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub place_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub analysis_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub analysis_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub analysis_bar: TemplateChild<gtk::ProgressBar>,
        pub analysis: RefCell<Option<super::AnalysisActions>>,
        pub analysis_is_followed: Cell<bool>,
        #[template_child]
        pub figures_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub chart_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub ring_chart: TemplateChild<PigouneRingChart>,
        #[template_child]
        pub total_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub total_caption: TemplateChild<gtk::Label>,
        #[template_child]
        pub legend_grid: TemplateChild<gtk::Grid>,
        #[template_child]
        pub measure_toggles: TemplateChild<adw::ToggleGroup>,
        #[template_child]
        pub counts_box: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub colors_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub colors_bar: TemplateChild<PigouneStackedBar>,
        #[template_child]
        pub colors_legend: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub records_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub records_list: TemplateChild<gtk::ListBox>,
        #[template_child]
        pub disk_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub disk_bar: TemplateChild<PigouneStackedBar>,
        #[template_child]
        pub disk_legend: TemplateChild<adw::WrapBox>,
        #[template_child]
        pub location_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub disk_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub thumbnails_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub thumbnails_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub image_text_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub image_text_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub toolbar: TemplateChild<adw::ToolbarView>,
        #[template_child]
        pub export_tree: TemplateChild<gtk::Box>,
        #[template_child]
        pub export_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub created_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub format_row: TemplateChild<adw::ActionRow>,
        #[template_child]
        pub health_page: TemplateChild<PigouneHealthPage>,
        #[template_child]
        pub duplicates_page: TemplateChild<PigouneDuplicatesPage>,
        pub root: RefCell<PathBuf>,
        pub shares: RefCell<Vec<FormatShare>>,
        pub storage: RefCell<Option<StorageUse>>,
        pub record_ids: RefCell<Vec<AssetId>>,
        pub on_show: RefCell<Option<super::ShowCallback>>,
        pub clear_thumbnails: RefCell<Option<super::ClearCallback>>,
        pub export_library: RefCell<Option<super::ExportCallback>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PigouneLibraryInfoDialog {
        const NAME: &'static str = "PigouneLibraryInfoDialog";
        type Type = super::PigouneLibraryInfoDialog;
        type ParentType = adw::Dialog;

        fn class_init(class: &mut Self::Class) {
            PigouneRingChart::ensure_type();
            PigouneStackedBar::ensure_type();
            PigouneHealthPage::ensure_type();
            PigouneDuplicatesPage::ensure_type();
            class.bind_template();
            class.bind_template_instance_callbacks();
        }

        fn instance_init(object: &glib::subclass::InitializingObject<Self>) {
            object.init_template();
        }
    }

    impl ObjectImpl for PigouneLibraryInfoDialog {}
    impl WidgetImpl for PigouneLibraryInfoDialog {}
    impl AdwDialogImpl for PigouneLibraryInfoDialog {}
}

glib::wrapper! {
    pub struct PigouneLibraryInfoDialog(ObjectSubclass<imp::PigouneLibraryInfoDialog>)
        @extends adw::Dialog, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::ShortcutManager;
}

#[gtk::template_callbacks]
impl PigouneLibraryInfoDialog {
    pub fn history_changed(&self) {
        self.imp().duplicates_page.history_changed();
    }

    pub fn new(
        report: LibraryReport,
        on_show: impl Fn(AssetId) + 'static,
        clear_thumbnails: impl Fn() -> Result<(), String> + 'static,
        export_library: impl Fn() + 'static,
        analysis: AnalysisActions,
        health: HealthActions,
        duplicates: DuplicateActions,
    ) -> Self {
        let LibraryReport {
            name,
            root,
            overview,
            shares,
            storage,
            records,
            record_thumbnails,
            colors,
            export_outline,
        } = report;
        let (name, root, overview) = (name.as_str(), root.as_path(), &overview);
        let dialog: Self = glib::Object::new();
        let imp = dialog.imp();
        imp.on_show.replace(Some(Box::new(on_show)));
        imp.clear_thumbnails
            .replace(Some(Box::new(clear_thumbnails)));
        imp.export_library.replace(Some(Box::new(export_library)));
        imp.analysis.replace(Some(analysis));
        dialog.follow_analysis();
        imp.export_button.set_sensitive(overview.resources > 0);
        dialog.show_export_outline(&export_outline);
        imp.health_page.connect_actions(health);
        imp.duplicates_page.connect_actions(duplicates);
        dialog.connect_closed(|dialog| {
            dialog.imp().health_page.cancel();
            dialog.imp().duplicates_page.cancel();
        });
        imp.root.replace(root.to_path_buf());
        imp.records_box.set_visible(overview.resources > 1);
        dialog.show_records(&records, &record_thumbnails);
        imp.chart_box.set_visible(overview.resources > 0);
        imp.shares.replace(shares);
        imp.storage.replace(Some(storage));
        dialog.show_measure(Measure::Weight);
        imp.disk_box.set_opacity(0.0);
        imp.thumbnails_row.set_subtitle(&gettext("Calculating…"));
        imp.thumbnails_button.set_sensitive(false);
        dialog.show_colors(&colors);
        imp.name_label.set_label(name);
        let place = host_path::shown_path(root).to_string_lossy().to_string();
        imp.place_label.set_label(&place);
        imp.place_label.set_tooltip_text(Some(&place));
        dialog.show_figures(overview);
        imp.location_row.set_subtitle(&place);
        imp.disk_row.set_subtitle(&gettext("Calculating…"));
        imp.created_row.set_visible(overview.created_at.is_some());
        if let Some(created_at) = overview.created_at {
            imp.created_row.set_subtitle(&date_text(created_at));
        }
        imp.format_row
            .set_subtitle(&compatibility_text(overview.format_version));
        dialog.measure_the_disk_in_the_background();
        dialog
    }

    fn follow_analysis(&self) {
        let is_followed = &self.imp().analysis_is_followed;
        if self.show_analysis() && !is_followed.replace(true) {
            self.keep_analysis_current();
        }
    }

    fn keep_analysis_current(&self) {
        glib::timeout_add_seconds_local(
            ANALYSIS_REFRESH_SECONDS,
            glib::clone!(
                #[weak(rename_to = dialog)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if dialog.show_analysis() {
                        glib::ControlFlow::Continue
                    } else {
                        dialog.imp().analysis_is_followed.set(false);
                        glib::ControlFlow::Break
                    }
                }
            ),
        );
    }

    fn show_analysis(&self) -> bool {
        let is_checking = self.show_image_text_progress();
        let imp = self.imp();
        let (waiting, total) = imp
            .analysis
            .borrow()
            .as_ref()
            .map_or((0, 0), |actions| (actions.backlog)());
        imp.analysis_box.set_visible(waiting > 0);
        if waiting == 0 {
            return is_checking;
        }
        let done = total.saturating_sub(waiting);
        let is_paused = matches!(
            self.image_text_progress(),
            Some(ImageTextProgress::Read {
                is_paused: true,
                ..
            })
        );
        imp.analysis_label.set_label(&if is_paused {
            paused_text()
        } else {
            ngettext(
                "Analysis in progress: {done} of {total} asset. Pigoune works quietly, only while you are not using it.",
                "Analysis in progress: {done} of {total} assets. Pigoune works quietly, only while you are not using it.",
                u32::try_from(total).unwrap_or(u32::MAX),
            )
            .replace("{done}", &done.to_string())
            .replace("{total}", &total.to_string())
        });
        imp.analysis_bar.set_fraction(ratio(done, total));
        true
    }

    fn measure_the_disk_in_the_background(&self) {
        let root = self.root();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = dialog)]
            self,
            async move {
                let facts = gio::spawn_blocking(move || DiskFacts {
                    thumbnails: pigoune_core::thumbnail_cache_bytes_in(&root),
                    space: disk_space(&root),
                    kind: disk_text(&root),
                })
                .await
                .unwrap_or_else(|_| DiskFacts {
                    thumbnails: 0,
                    space: None,
                    kind: gettext("Internal disk"),
                });
                dialog.show_disk_facts(&facts);
            }
        ));
    }

    fn show_disk_facts(&self, facts: &DiskFacts) {
        let imp = self.imp();
        let storage = {
            let mut stored = imp.storage.borrow_mut();
            let Some(current) = stored.as_mut() else {
                return;
            };
            current.thumbnails = facts.thumbnails;
            *current
        };
        self.show_thumbnail_bytes(facts.thumbnails);
        imp.disk_legend.remove_all();
        self.show_disk_space_of(facts.space, &storage);
        imp.disk_box.set_opacity(1.0);
        imp.disk_row.set_subtitle(&facts.kind);
    }

    pub fn present_fitting(&self, parent: &impl IsA<gtk::Widget>) {
        let room = parent.width() - PARENT_MARGIN;
        if room > 0 {
            self.set_content_width(self.content_width().min(room));
        }
        let (_, measured, _, _) = self
            .imp()
            .toolbar
            .measure(gtk::Orientation::Vertical, self.content_width());
        let natural = if self.content_width() < TABS_ON_TOP_FROM {
            measured + BOTTOM_BAR_HEIGHT
        } else {
            measured
        };
        let available = parent.height() - PARENT_MARGIN;
        let height = if available > 0 {
            natural.min(available)
        } else {
            natural
        };
        self.set_content_height(height.max(SHORTEST_HEIGHT));
        self.present(Some(parent));
    }

    fn show_records(
        &self,
        records: &LibraryRecords,
        record_thumbnails: &HashMap<AssetId, PathBuf>,
    ) {
        let entries = [
            (RecordKind::Heaviest, &records.heaviest),
            (RecordKind::Largest, &records.largest),
            (RecordKind::Newest, &records.newest),
            (RecordKind::Oldest, &records.oldest),
        ];
        let imp = self.imp();
        for (kind, asset) in entries {
            let Some(asset) = asset else {
                continue;
            };
            let thumbnail_file = record_thumbnails
                .get(&asset.id)
                .cloned()
                .unwrap_or_default();
            imp.records_list
                .append(&self.record_row(kind, asset, thumbnail_file));
            imp.record_ids.borrow_mut().push(asset.id);
        }
    }

    fn record_row(
        &self,
        kind: RecordKind,
        asset: &Asset,
        thumbnail_file: PathBuf,
    ) -> adw::ActionRow {
        let row = adw::ActionRow::builder()
            .title(kind.title())
            .subtitle(kind.detail(asset))
            .use_markup(false)
            .activatable(true)
            .build();
        let picture = gtk::Image::builder()
            .pixel_size(RECORD_THUMBNAIL_SIDE)
            .valign(gtk::Align::Center)
            .build();
        row.add_prefix(&picture);
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let file = pigoune_core::OriginalFile::new(&self.root(), asset.id, &asset.stored_path).ok();
        glib::spawn_future_local(glib::clone!(
            #[weak]
            picture,
            async move {
                if let Some(texture) =
                    thumbnails::thumbnail_of(file.as_ref(), &thumbnail_file).await
                {
                    picture.set_paintable(Some(&texture));
                }
            }
        ));
        row
    }

    #[template_callback]
    fn on_record_activated(&self, row: &gtk::ListBoxRow) {
        let imp = self.imp();
        let Some(id) = usize::try_from(row.index())
            .ok()
            .and_then(|index| imp.record_ids.borrow().get(index).copied())
        else {
            return;
        };
        self.close();
        if let Some(on_show) = imp.on_show.borrow().as_ref() {
            on_show(id);
        }
    }

    #[template_callback]
    fn on_measure_changed(&self) {
        let measure = if self.imp().measure_toggles.active_name().as_deref() == Some(COUNT_TOGGLE) {
            Measure::Count
        } else {
            Measure::Weight
        };
        self.show_measure(measure);
    }

    fn show_measure(&self, measure: Measure) {
        let imp = self.imp();
        let slices = chart_slices::slices(&imp.shares.borrow(), measure);
        imp.ring_chart.set_parts(
            slices
                .iter()
                .map(|slice| (fraction(slice.fraction), rgba(slice.color)))
                .collect(),
        );
        imp.ring_chart
            .update_property(&[gtk::accessible::Property::Label(&chart_description(
                &slices,
            ))]);
        let resources = imp
            .shares
            .borrow()
            .iter()
            .map(|share| share.count)
            .sum::<usize>();
        let bytes = imp.storage.borrow().map_or(0, |storage| storage.resources);
        match measure {
            Measure::Weight => {
                imp.total_label.set_label(&glib::format_size(bytes));
                imp.total_caption.set_label(&gettext("in total"));
            }
            Measure::Count => {
                imp.total_label.set_label(&resources.to_string());
                imp.total_caption.set_label(&ngettext(
                    "asset",
                    "assets",
                    u32::try_from(resources).unwrap_or(u32::MAX),
                ));
            }
        }
        self.fill_legend(&slices);
    }

    fn fill_legend(&self, slices: &[Slice]) {
        let grid = &self.imp().legend_grid;
        while let Some(child) = grid.first_child() {
            grid.remove(&child);
        }
        for (row, slice) in (0..).zip(slices) {
            let cells = [
                dot(slice.color),
                legend_cell(&slice.label, gtk::Align::Start, &[]),
                legend_cell(
                    &glib::format_size(slice.bytes),
                    gtk::Align::End,
                    &["numeric"],
                ),
                legend_cell(
                    &slice.count.to_string(),
                    gtk::Align::End,
                    &["numeric", "dim-label"],
                ),
                legend_cell(
                    &percent_text(slice.fraction),
                    gtk::Align::End,
                    &["numeric", "dim-label"],
                ),
            ];
            for (column, cell) in (0..).zip(cells) {
                grid.attach(&cell, column, row, 1, 1);
            }
        }
    }

    fn show_figures(&self, overview: &LibraryOverview) {
        let imp = self.imp();
        let amount = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        let figures = [
            (
                overview.resources,
                ngettext("Asset", "Assets", amount(overview.resources)),
            ),
            (
                overview.collections,
                ngettext("Collection", "Collections", amount(overview.collections)),
            ),
            (
                overview.tags,
                ngettext("Tag", "Tags", amount(overview.tags)),
            ),
            (
                overview.favorites,
                ngettext("Favorite", "Favorites", amount(overview.favorites)),
            ),
        ];
        for (count, caption) in figures {
            imp.figures_list.append(&figure_row(count, &caption));
        }
        let counts = [
            ngettext(
                "{count} animated",
                "{count} animated",
                amount(overview.animated),
            )
            .replace("{count}", &overview.animated.to_string()),
            gettext("{count} SVG").replace("{count}", &overview.vectors.to_string()),
            ngettext(
                "{count} in the trash",
                "{count} in the trash",
                amount(overview.in_trash),
            )
            .replace("{count}", &overview.in_trash.to_string()),
        ];
        for text in counts {
            let pill = gtk::Label::builder()
                .label(text)
                .css_classes(["tag-pill", "numeric"])
                .build();
            imp.counts_box.append(&pill);
        }
    }

    fn show_colors(&self, colors: &[ColorShare]) {
        let imp = self.imp();
        imp.colors_box.set_visible(!colors.is_empty());
        let total: usize = colors.iter().map(|share| share.count).sum();
        imp.colors_bar.set_parts(
            colors
                .iter()
                .map(|share| {
                    (
                        fraction(chart_slices::ratio(share.count as u64, total as u64)),
                        rgba(asset_colors::color_hex(share.color)),
                    )
                })
                .collect(),
        );
        let description = colors
            .iter()
            .map(|share| format!("{} {}", asset_colors::color_name(share.color), share.count))
            .collect::<Vec<_>>()
            .join(", ");
        imp.colors_bar
            .update_property(&[gtk::accessible::Property::Label(&description)]);
        for share in colors {
            imp.colors_legend
                .append(&color_chips::pill(share.color, Some(share.count)));
        }
    }

    fn show_disk_space(&self, root: &Path, storage: &StorageUse) {
        self.show_disk_space_of(disk_space(root), storage);
    }

    fn show_disk_space_of(&self, disk: Option<(u64, u64)>, storage: &StorageUse) {
        let imp = self.imp();
        let library_parts = [
            (storage.resources, RESOURCES_COLOR, gettext("Assets {size}")),
            (
                storage.thumbnails,
                THUMBNAILS_COLOR,
                gettext("Thumbnails {size}"),
            ),
            (storage.database, DATABASE_COLOR, gettext("Database {size}")),
            (storage.trash, TRASH_COLOR, gettext("Trash {size}")),
        ];
        let whole = disk.map_or(storage.total(), |(size, _)| size);
        let mut parts: Vec<(u64, &str)> = library_parts
            .iter()
            .map(|(bytes, color, _)| (*bytes, *color))
            .collect();
        for (bytes, color, text) in &library_parts {
            imp.disk_legend.append(&legend_item(
                color,
                &text.replace("{size}", &glib::format_size(*bytes)),
            ));
        }
        if let Some((size, free)) = disk {
            let others = size.saturating_sub(free).saturating_sub(storage.total());
            parts.push((others, OTHER_FILES_COLOR));
            parts.push((free, FREE_SPACE_COLOR));
            imp.disk_legend.append(&legend_item(
                OTHER_FILES_COLOR,
                &gettext("Other files {size}").replace("{size}", &glib::format_size(others)),
            ));
            let free_text = gtk::Label::builder()
                .label(disk_plain_text(free, size))
                .css_classes(["caption", "dim-label"])
                .build();
            imp.disk_legend.append(&free_text);
            imp.disk_bar
                .update_property(&[gtk::accessible::Property::Label(&disk_plain_text(
                    free, size,
                ))]);
        }
        imp.disk_bar.set_parts(
            parts
                .into_iter()
                .map(|(bytes, color)| (fraction(chart_slices::ratio(bytes, whole)), rgba(color)))
                .collect(),
        );
    }

    fn root(&self) -> PathBuf {
        self.imp().root.borrow().clone()
    }

    fn show_thumbnail_bytes(&self, bytes: u64) {
        let imp = self.imp();
        imp.thumbnails_row.set_subtitle(&glib::format_size(bytes));
        imp.thumbnails_button.set_sensitive(bytes > 0);
    }

    #[template_callback]
    fn on_clear_thumbnails_clicked(&self) {
        let imp = self.imp();
        let Some(storage) = imp.storage.borrow().as_ref().copied() else {
            return;
        };
        let outcome = imp
            .clear_thumbnails
            .borrow()
            .as_ref()
            .map_or(Ok(()), |clear| clear());
        let message = match outcome {
            Ok(()) => {
                let cleared = StorageUse {
                    thumbnails: 0,
                    ..storage
                };
                imp.storage.replace(Some(cleared));
                self.show_thumbnail_bytes(0);
                imp.disk_legend.remove_all();
                self.show_disk_space(&self.root(), &cleared);
                freed_text(storage.thumbnails)
            }
            Err(reason) => failure_text(&reason),
        };
        toasts::announce(&imp.toast_overlay, &adw::Toast::new(&message));
    }

    fn image_text_progress(&self) -> Option<ImageTextProgress> {
        let actions = self.imp().analysis.borrow();
        (actions.as_ref()?.image_text)()
    }

    fn show_image_text_progress(&self) -> bool {
        let imp = self.imp();
        let progress = self.image_text_progress();
        let is_checking = matches!(progress, Some(ImageTextProgress::Checking));
        imp.image_text_row.set_visible(progress.is_some());
        let (subtitle, can_read_again) = match progress {
            Some(ImageTextProgress::Read {
                done,
                total,
                is_paused,
            }) => {
                let read = read_images_text(done, total);
                let subtitle = if is_paused {
                    format!("{read}\n{}", paused_text())
                } else {
                    read
                };
                (subtitle, done > 0)
            }
            Some(ImageTextProgress::Checking) => (gettext("Calculating…"), false),
            _ => (gettext("The text reader is not available"), false),
        };
        imp.image_text_row.set_subtitle(&subtitle);
        imp.image_text_button.set_sensitive(can_read_again);
        is_checking
    }

    #[template_callback]
    fn on_read_text_again_clicked(&self) {
        let Some(ImageTextProgress::Read { done, .. }) = self.image_text_progress() else {
            return;
        };
        let alert = adw::AlertDialog::new(
            Some(&counted(
                &ngettext(
                    "Read the Text of {count} Image Again?",
                    "Read the Text of {count} Images Again?",
                    plural_of(done),
                ),
                done,
            )),
            Some(&gettext(
                "Pigoune reads quietly, only while you are not using it, so this can take a while. The text already found can still be searched in the meantime.",
            )),
        );
        alert.add_response(CANCEL_RESPONSE, &gettext("_Cancel"));
        alert.add_response(READ_AGAIN_RESPONSE, &gettext("_Read Again"));
        alert.set_response_appearance(READ_AGAIN_RESPONSE, adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some(CANCEL_RESPONSE));
        alert.set_close_response(CANCEL_RESPONSE);
        alert.connect_response(
            Some(READ_AGAIN_RESPONSE),
            glib::clone!(
                #[weak(rename_to = dialog)]
                self,
                move |_, _| dialog.read_text_again(done)
            ),
        );
        alert.present(Some(self));
    }

    fn read_text_again(&self, images: u64) {
        let outcome = self
            .imp()
            .analysis
            .borrow()
            .as_ref()
            .map_or(Ok(()), |actions| (actions.read_text_again)());
        let message = match outcome {
            Ok(()) => counted(
                &ngettext(
                    "The text of {count} image will be read again",
                    "The text of {count} images will be read again",
                    plural_of(images),
                ),
                images,
            ),
            Err(reason) => gettext("The text of the images cannot be read again: {reason}")
                .replace("{reason}", &reason),
        };
        self.follow_analysis();
        toasts::announce(&self.imp().toast_overlay, &adw::Toast::new(&message));
    }

    fn show_export_outline(&self, outline: &ExportOutline) {
        let tree = &self.imp().export_tree;
        tree.append(&tree_line(0, &outline.root, None));
        for folder in &outline.folders {
            tree.append(&tree_line(folder.depth, &folder.name, Some(folder.files)));
        }
        if outline.more > 0 {
            tree.append(&more_folders_line(outline.more));
        }
    }

    #[template_callback]
    fn on_export_clicked(&self) {
        let export = self.imp().export_library.take();
        self.close();
        if let Some(export) = export {
            export();
        }
    }

    #[template_callback]
    fn on_copy_location_clicked(&self) {
        self.clipboard()
            .set_text(&host_path::shown_path(&self.root()).to_string_lossy());
        toasts::announce(
            &self.imp().toast_overlay,
            &adw::Toast::new(&gettext("Location copied")),
        );
    }

    #[template_callback]
    fn on_open_folder_clicked(&self) {
        let folder = gio::File::for_path(self.root());
        let window = WidgetExt::root(self).and_downcast::<gtk::Window>();
        gtk::FileLauncher::new(Some(&folder)).launch(
            window.as_ref(),
            gio::Cancellable::NONE,
            launch_failure::explained_over(self, gettext("Unable to Open the Folder")),
        );
    }
}

const TREE_INDENT: i32 = 22;
const TABS_ON_TOP_FROM: i32 = 860;
const BOTTOM_BAR_HEIGHT: i32 = 58;
const SHORTEST_HEIGHT: i32 = 400;
const PARENT_MARGIN: i32 = 48;

fn tree_line(depth: usize, name: &str, files: Option<usize>) -> gtk::Widget {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.set_margin_start(TREE_INDENT * i32::try_from(depth).unwrap_or(0));
    line.append(&gtk::Image::from_icon_name("folder-symbolic"));
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    if files.is_none() {
        label.add_css_class("heading");
    }
    line.append(&label);
    if let Some(files) = files {
        let count = gtk::Label::new(Some(&files_text(files)));
        count.add_css_class("caption");
        count.add_css_class("dim-label");
        line.append(&count);
    }
    line.upcast()
}

fn plural_of(count: u64) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn counted(text: &str, count: u64) -> String {
    text.replace("{count}", &count.to_string())
}

pub(crate) fn paused_text() -> String {
    gettext("Paused while the computer is saving power. The reading will resume by itself.")
}

pub(crate) fn read_images_text(done: u64, total: u64) -> String {
    ngettext(
        "{done} of {total} image read",
        "{done} of {total} images read",
        plural_of(total),
    )
    .replace("{done}", &done.to_string())
    .replace("{total}", &total.to_string())
}

fn more_folders_line(count: usize) -> gtk::Widget {
    let label = gtk::Label::new(Some(
        &ngettext(
            "… and {count} more folder",
            "… and {count} more folders",
            u32::try_from(count).unwrap_or(u32::MAX),
        )
        .replace("{count}", &count.to_string()),
    ));
    label.set_xalign(0.0);
    label.set_margin_start(TREE_INDENT);
    label.add_css_class("caption");
    label.add_css_class("dim-label");
    label.upcast()
}

fn files_text(count: usize) -> String {
    ngettext(
        "{count} file",
        "{count} files",
        u32::try_from(count).unwrap_or(u32::MAX),
    )
    .replace("{count}", &count.to_string())
}

fn freed_text(bytes: u64) -> String {
    gettext("{size} freed, thumbnails are made again when needed")
        .replace("{size}", &glib::format_size(bytes))
}

fn failure_text(reason: &str) -> String {
    gettext("Unable to clear the thumbnails: {reason}").replace("{reason}", reason)
}

fn figure_row(count: usize, caption: &str) -> adw::ActionRow {
    let number = gtk::Label::builder()
        .label(count.to_string())
        .valign(gtk::Align::Center)
        .css_classes(["title-4", "numeric"])
        .build();
    let row = adw::ActionRow::builder().title(caption).build();
    row.add_suffix(&number);
    row
}

#[derive(Clone, Copy)]
enum RecordKind {
    Heaviest,
    Largest,
    Newest,
    Oldest,
}

impl RecordKind {
    fn title(self) -> String {
        match self {
            Self::Heaviest => gettext("Heaviest"),
            Self::Largest => gettext("Largest"),
            Self::Newest => gettext("Newest"),
            Self::Oldest => gettext("Oldest"),
        }
    }

    fn detail(self, asset: &Asset) -> String {
        let detail = match self {
            Self::Heaviest => glib::format_size(asset.byte_size).to_string(),
            Self::Largest => asset.dimensions.map_or_else(String::new, |size| {
                format!("{} × {}", size.width(), size.height())
            }),
            Self::Newest | Self::Oldest => gettext("added on {date}").replace(
                "{date}",
                &asset_facts::added_at_text(asset.added_at_unix_ms),
            ),
        };
        format!("{} · {detail}", asset.display_name)
    }
}

fn chart_description(slices: &[Slice]) -> String {
    slices
        .iter()
        .map(|slice| format!("{} {}", slice.label, percent_text(slice.fraction)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn percent_text(fraction: f64) -> String {
    gettext("{percent} %").replace("{percent}", &format!("{:.0}", fraction * 100.0))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a share between zero and one is drawn with float precision"
)]
fn fraction(value: f64) -> f32 {
    value as f32
}

fn rgba(color: &str) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::parse(color).unwrap_or(gtk::gdk::RGBA::BLACK)
}

fn dot(color: &str) -> gtk::Widget {
    let label = gtk::Label::new(None);
    label.set_markup(&format!("<span foreground=\"{color}\">●</span>"));
    label.upcast()
}

fn legend_item(color: &str, text: &str) -> gtk::Widget {
    let item = gtk::Box::builder().spacing(6).build();
    item.append(&dot(color));
    item.append(
        &gtk::Label::builder()
            .label(text)
            .css_classes(["caption"])
            .build(),
    );
    item.upcast()
}

fn legend_cell(text: &str, align: gtk::Align, classes: &[&str]) -> gtk::Widget {
    let label = gtk::Label::builder().label(text).halign(align).build();
    for class in classes {
        label.add_css_class(class);
    }
    label.upcast()
}

struct DiskFacts {
    thumbnails: u64,
    space: Option<(u64, u64)>,
    kind: String,
}

fn disk_space(root: &Path) -> Option<(u64, u64)> {
    let info = gio::File::for_path(root)
        .query_filesystem_info("filesystem::size,filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    let size = info.attribute_uint64("filesystem::size");
    let free = info.attribute_uint64("filesystem::free");
    (size > 0).then_some((size, free.min(size)))
}

fn disk_plain_text(free: u64, size: u64) -> String {
    gettext("{free} free of {size}")
        .replace("{free}", &glib::format_size(free))
        .replace("{size}", &glib::format_size(size))
}

fn compatibility_text(format_version: u32) -> String {
    let version = oldest_compatible_version(format_version).unwrap_or(VERSION);
    gettext("Pigoune {version} or later").replace("{version}", version)
}

fn disk_text(root: &Path) -> String {
    let removable = gio::File::for_path(root)
        .find_enclosing_mount(gio::Cancellable::NONE)
        .is_ok_and(|mount| mount.can_eject());
    if removable {
        gettext("Removable disk")
    } else {
        gettext("Internal disk")
    }
}

fn date_text(moment: std::time::SystemTime) -> String {
    moment
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        .map_or_else(|| gettext("Unknown date"), day_of)
}

fn day_of(unix_seconds: i64) -> String {
    glib::DateTime::from_unix_local(unix_seconds)
        .and_then(|date| date.format(&gettext("%B %-d, %Y")))
        .map_or_else(|_| gettext("Unknown date"), |text| text.to_string())
}
