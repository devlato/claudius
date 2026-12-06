//! What a Mac asks of the ludwie app that its window library, winit, does not pass on: the files to open, when a
//! project is double-clicked in the Finder, dropped on the app's icon in the Dock, or opened with Open With; and where
//! the window's own buttons go, on the line of the studio's top bar, which is the window's title bar.
//!
//! The system sends an app the files to open as an Apple Event, "open documents". AppKit answers it by calling the
//! application's delegate, which winit sets to one of its own that takes no files, and which cannot be replaced
//! without stopping winit's event loop from starting. So a handler of this crate's own answers that one event in
//! place of AppKit's, put in place when the app is about to finish launching
//! (`NSApplicationWillFinishLaunchingNotification`): after AppKit has put its own handlers in place, and before the
//! files the app was opened with arrive, which is when Apple's guide to Apple Events has a handler that replaces one
//! of AppKit's put in place.
//!
//! It is the one crate of ludwie with `unsafe` code, since every call into the Objective-C runtime is unsafe in
//! Rust's terms; each block says why it holds. Elsewhere than on a Mac the crate is empty: Windows and Linux start
//! the program with the file to open as its argument (`ludwie studio FILE`).

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::path::PathBuf;

/// Starts taking the files the system asks the app to open: each time it asks, `open` gets them, on the main thread,
/// the files the app was opened with as well as those opened while it runs. Call it once, on the main thread, before
/// the event loop runs (before `eframe::run_native`). Called on another thread it does nothing, as it does on
/// systems other than macOS.
pub fn on_open_files(open: impl Fn(Vec<PathBuf>) + 'static) {
    #[cfg(target_os = "macos")]
    mac::listen(Box::new(open));
    #[cfg(not(target_os = "macos"))]
    let _ = open;
}

/// Keeps the close, minimize and zoom buttons of each window whose content runs under a hidden title bar (the studio's,
/// not a panel such as the Open and Save dialogs) on the line of its top bar:
/// their middles `middle` points below the window's top, the close button's left edge `left` points from the window's,
/// the other two after it as AppKit spaces them. AppKit puts them back where a title bar of its own has them each time
/// it lays a window out (its first showing, a resize, a return from full screen, the window coming to the front or
/// going behind), so they are moved again after each, before the window is drawn; in full screen AppKit keeps them, in
/// the bar that slides down from the menu bar. Call it once, on the main thread, before the event loop runs; elsewhere
/// than on a Mac, or called on another thread, it does nothing.
pub fn window_buttons_at(middle: f64, left: f64) {
    #[cfg(target_os = "macos")]
    mac::buttons_at(middle, left);
    #[cfg(not(target_os = "macos"))]
    let _ = (middle, left);
}

/// Marks the file at `path` as one whose extension the Finder hides, as a save dialog does when its Hide extension box is
/// ticked: a project the app saves then shows as its name, with ludwie's icon, wherever the person has not asked the
/// Finder to show every extension. Whether it was marked. Elsewhere than on a Mac it does nothing: Windows hides the
/// extension of a type it knows, and Linux shows them all.
pub fn hide_extension(path: &std::path::Path) -> bool {
    #[cfg(target_os = "macos")]
    let marked = mac::hide_extension(path);
    #[cfg(not(target_os = "macos"))]
    let marked = {
        let _ = path;
        false
    };
    marked
}

/// Gives the file at `path` the picture `image` (a JPEG or a PNG) for its icon in the Finder, as a sleeve shows a
/// record: a project the app saves shows the cover Publish keeps with it. Whether it was set. Elsewhere than on a Mac
/// it does nothing: a Linux file manager shows a project's cover through the thumbnailer the packages install.
pub fn set_icon(path: &std::path::Path, image: &[u8]) -> bool {
    #[cfg(target_os = "macos")]
    let set = mac::set_icon(path, image);
    #[cfg(not(target_os = "macos"))]
    let set = {
        let _ = (path, image);
        false
    };
    set
}

/// Takes away a picture the file at `path` shows for its icon in the Finder (a cover an earlier save gave it, or one the
/// person chose), so that it shows ludwie's icon again: a project saved without a cover over one that had one. Whether
/// the Finder took it. Elsewhere than on a Mac it does nothing.
pub fn clear_icon(path: &std::path::Path) -> bool {
    #[cfg(target_os = "macos")]
    let cleared = mac::clear_icon(path);
    #[cfg(not(target_os = "macos"))]
    let cleared = {
        let _ = path;
        false
    };
    cleared
}

/// Where the window's buttons go, in a title bar's own terms: the height of the strip at the window's top they are
/// centred in, and each one's left edge, from the close button's at `left` on, `step` apart (AppKit's spacing).
pub fn buttons_layout(middle: f64, left: f64, step: f64) -> (f64, [f64; 3]) {
    (2.0 * middle, [left, left + step, left + 2.0 * step])
}

#[cfg(target_os = "macos")]
mod mac {
    use std::path::PathBuf;

    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationWillFinishLaunchingNotification, NSButton, NSWindow, NSWindowButton,
        NSWindowDidBecomeKeyNotification, NSWindowDidChangeOcclusionStateNotification,
        NSWindowDidEndLiveResizeNotification, NSWindowDidExitFullScreenNotification, NSWindowDidResignKeyNotification,
        NSWindowDidResizeNotification, NSWindowDidUpdateNotification, NSWindowStyleMask,
    };
    use objc2_foundation::{
        NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSPoint,
    };

    /// `kCoreEventClass`, "aevt": the events every app answers
    pub(crate) const CORE_EVENTS: u32 = u32::from_be_bytes(*b"aevt");
    /// `kAEOpenDocuments`, "odoc": open these files
    pub(crate) const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
    /// `keyDirectObject`, "----": what an event acts on, here the files
    pub(crate) const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

    pub(crate) struct Ivars {
        open: Box<dyn Fn(Vec<PathBuf>)>,
    }

    define_class!(
        // SAFETY: NSObject asks nothing of a subclass, and `Listener` does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LudwieOpenFiles"]
        #[ivars = Ivars]
        pub(crate) struct Listener;

        unsafe impl NSObjectProtocol for Listener {}

        impl Listener {
            /// AppKit's handlers are in place: this object answers "open documents" in place of AppKit's.
            // SAFETY: a notification's observer is sent `- (void)name:(NSNotification *)notification`.
            #[unsafe(method(willFinishLaunching:))]
            fn will_finish_launching(&self, _notification: &NSNotification) {
                let events = NSAppleEventManager::sharedAppleEventManager();
                // SAFETY: the manager sends its handler `- (void)name:(NSAppleEventDescriptor *)event
                // withReplyEvent:(NSAppleEventDescriptor *)reply`, which this object answers (below), and holds it
                // without keeping it: it lives as long as the program (`listen`). An event's class and its ID are
                // four-character codes, 32-bit unsigned integers.
                unsafe {
                    let _: () = msg_send![
                        &*events,
                        setEventHandler: self,
                        andSelector: sel!(openDocuments:withReplyEvent:),
                        forEventClass: CORE_EVENTS,
                        andEventID: OPEN_DOCUMENTS
                    ];
                }
            }

            // SAFETY: the signature an Apple Event's handler is sent (above).
            #[unsafe(method(openDocuments:withReplyEvent:))]
            fn open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
                let files = files(event);
                if !files.is_empty() {
                    (self.ivars().open)(files);
                }
            }
        }
    );

    /// Puts the listener in place (`super::on_open_files`).
    pub(crate) fn listen(open: Box<dyn Fn(Vec<PathBuf>)>) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let this = Listener::alloc(mtm).set_ivars(Ivars { open });
        // SAFETY: NSObject's `init`, on an object of a subclass just allocated, with its own fields set.
        let listener: Retained<Listener> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the observer answers the selector with the signature an observer is sent, and lives as long as the
        // program (below); the name is AppKit's own constant.
        unsafe {
            center.addObserver_selector_name_object(
                &listener,
                sel!(willFinishLaunching:),
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
            );
        }
        // the notification centre and the event manager hold it without keeping it: it lives as long as the program
        std::mem::forget(listener);
    }

    /// where `window_buttons_at` puts the buttons
    pub(crate) struct Place {
        middle: f64,
        left: f64,
    }

    define_class!(
        // SAFETY: NSObject asks nothing of a subclass, and `Keeper` does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LudwieWindowButtons"]
        #[ivars = Place]
        pub(crate) struct Keeper;

        unsafe impl NSObjectProtocol for Keeper {}

        impl Keeper {
            /// A window was laid out again: its buttons go back on the top bar's line.
            // SAFETY: a notification's observer is sent `- (void)name:(NSNotification *)notification`.
            #[unsafe(method(laidOut:))]
            fn laid_out(&self, notification: &NSNotification) {
                if let Some(window) = notification.object().and_then(|o| o.downcast::<NSWindow>().ok()) {
                    place(&window, self.ivars().middle, self.ivars().left);
                }
            }
        }
    );

    /// Puts the keeper in place, and the buttons of the windows already open (`super::window_buttons_at`).
    pub(crate) fn buttons_at(middle: f64, left: f64) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let this = Keeper::alloc(mtm).set_ivars(Place { middle, left });
        // SAFETY: NSObject's `init`, on an object of a subclass just allocated, with its own fields set.
        let keeper: Retained<Keeper> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: the observer answers the selector with the signature an observer is sent, and lives as long as the
        // program (below); the names are AppKit's own constants, and a nil object observes every window.
        unsafe {
            // a window shown for the first time changes from hidden to seen, whether or not it becomes the key window,
            // and every window is updated after each event the app handles: placed then too, they are in place before
            // the window's first frame is drawn, and a lay-out AppKit does that no other notice tells of is undone at
            // the next event (`place` does nothing when they are where they belong)
            for name in [
                NSWindowDidUpdateNotification,
                NSWindowDidChangeOcclusionStateNotification,
                NSWindowDidResizeNotification,
                NSWindowDidEndLiveResizeNotification,
                NSWindowDidExitFullScreenNotification,
                NSWindowDidBecomeKeyNotification,
                NSWindowDidResignKeyNotification,
            ] {
                center.addObserver_selector_name_object(&keeper, sel!(laidOut:), Some(name), None);
            }
        }
        let windows = NSApplication::sharedApplication(mtm).windows();
        for i in 0..windows.count() {
            place(&windows.objectAtIndex(i), middle, left);
        }
        // the notification centre holds it without keeping it: it lives as long as the program
        std::mem::forget(keeper);
    }

    /// The window's buttons on the line `middle` points below its top, the close button `left` points in: the strip
    /// of the window that holds them (AppKit's title bar container) made twice `middle` high at the window's top, and
    /// the buttons centred in it, spaced as AppKit spaced them.
    pub(crate) fn place(window: &NSWindow, middle: f64, left: f64) {
        // the studio's own windows only, whose content runs under a title bar they keep hidden (full-size content, a
        // transparent title bar): a panel AppKit draws a title bar for, such as the Open and Save dialogs, keeps its
        // buttons where AppKit put them; and none in full screen, where AppKit shows them itself
        let style = window.styleMask();
        if style.contains(NSWindowStyleMask::FullScreen)
            || !style.contains(NSWindowStyleMask::FullSizeContentView)
            || !window.titlebarAppearsTransparent()
        {
            return;
        }
        let buttons: Vec<Retained<NSButton>> =
            [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton]
                .into_iter()
                .filter_map(|b| window.standardWindowButton(b))
                .collect();
        let Some(close) = buttons.first() else { return };
        // SAFETY: a view's superview, which AppKit gives as a view or nil; a window button's are its title bar's view
        // and that view's container, AppKit's own.
        let Some(strip) = (unsafe { close.superview() }).and_then(|bar| unsafe { bar.superview() }) else { return };
        let size = close.frame().size;
        let step = buttons.get(1).map_or(size.width + 6.0, |next| next.frame().origin.x - close.frame().origin.x);
        let (height, lefts) = super::buttons_layout(middle, left, step);
        let y = (height - size.height) / 2.0;
        let near = |a: f64, b: f64| (a - b).abs() < 0.25;
        let at = close.frame().origin;
        if near(strip.frame().size.height, height) && near(at.x, lefts[0]) && near(at.y, y) {
            return;
        }
        let mut frame = strip.frame();
        frame.size.height = height;
        frame.origin.y = window.frame().size.height - height;
        strip.setFrame(frame);
        for (button, x) in buttons.iter().zip(lefts) {
            button.setFrameOrigin(NSPoint::new(x, y));
        }
    }

    /// The files an "open documents" event names: its direct object, a list of them or one alone, each read as a
    /// file's URL, whatever form it came in (an alias, a bookmark or a URL).
    pub(crate) fn files(event: &NSAppleEventDescriptor) -> Vec<PathBuf> {
        // SAFETY: `- (NSAppleEventDescriptor *)paramDescriptorForKeyword:(AEKeyword)keyword`, a keyword being a
        // four-character code, a 32-bit unsigned integer; nil when the event has no such parameter.
        let named: Option<Retained<NSAppleEventDescriptor>> =
            unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] };
        let Some(named) = named else { return Vec::new() };
        // a list's items count from 1
        let items: Vec<Retained<NSAppleEventDescriptor>> = match named.numberOfItems() {
            n if n > 0 => (1..=n).filter_map(|i| named.descriptorAtIndex(i)).collect(),
            _ => vec![named],
        };
        items.iter().filter_map(|item| item.fileURLValue()?.to_file_path()).collect()
    }

    /// `NSURLHasHiddenExtensionKey` set on the file at `path`; false for a path that is not text or a file that cannot
    /// take it (gone, or on a volume that keeps no such mark)
    pub fn hide_extension(path: &std::path::Path) -> bool {
        let Some(text) = path.to_str() else { return false };
        let url = objc2_foundation::NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(text));
        let yes = objc2_foundation::NSNumber::numberWithBool(true);
        let value: &objc2::runtime::AnyObject = &yes;
        // SAFETY: the key is Foundation's own constant, which lives as long as the process, and the value a file's
        // hidden-extension resource takes is an NSNumber holding a BOOL, as `yes` is.
        unsafe { url.setResourceValue_forKey_error(Some(value), objc2_foundation::NSURLHasHiddenExtensionKey) }.is_ok()
    }

    /// the picture `image` as the Finder's icon for the file at `path` (`NSWorkspace setIcon:forFile:options:`); false
    /// for a path that is not text, bytes that are no picture, or a file that cannot take an icon
    pub fn set_icon(path: &std::path::Path, image: &[u8]) -> bool {
        use objc2::AllocAnyThread;
        let Some(text) = path.to_str() else { return false };
        let data = objc2_foundation::NSData::with_bytes(image);
        let Some(picture) = objc2_app_kit::NSImage::initWithData(objc2_app_kit::NSImage::alloc(), &data) else {
            return false;
        };
        let options = objc2_app_kit::NSWorkspaceIconCreationOptions::empty();
        let file = objc2_foundation::NSString::from_str(text);
        objc2_app_kit::NSWorkspace::sharedWorkspace().setIcon_forFile_options(Some(&picture), &file, options)
    }

    /// no picture as the Finder's icon for the file at `path` (`NSWorkspace setIcon:nil forFile:options:` takes a custom
    /// icon away); false for a path that is not text or a file the Finder cannot change
    pub fn clear_icon(path: &std::path::Path) -> bool {
        let Some(text) = path.to_str() else { return false };
        let options = objc2_app_kit::NSWorkspaceIconCreationOptions::empty();
        let file = objc2_foundation::NSString::from_str(text);
        objc2_app_kit::NSWorkspace::sharedWorkspace().setIcon_forFile_options(None, &file, options)
    }
}

#[cfg(test)]
mod layout_tests {
    #[test]
    fn the_buttons_are_centred_on_the_bars_line_as_far_apart_as_appkit_spaces_them() {
        // the studio's bar is 58 points high; AppKit spaces its buttons 23 points apart (macOS 27)
        let (strip, lefts) = super::buttons_layout(29.0, 20.0, 23.0);
        assert_eq!(strip, 58.0, "a strip twice the line's depth centres a button of any height on the line");
        assert_eq!(lefts, [20.0, 43.0, 66.0]);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn a_project_saved_is_marked_to_show_as_its_name_in_the_finder() {
        let dir = std::env::temp_dir().join(format!("ludwie-hide-extension-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Glass Garden.ludwie");
        std::fs::write(&file, b"PK").unwrap();
        assert!(super::hide_extension(&file), "a file saved takes the mark");
        assert!(!super::hide_extension(&dir.join("gone.ludwie")), "a file that is not there does not");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_saved_with_a_cover_shows_it_as_its_icon_in_the_finder() {
        // the smallest PNG there is: one pixel
        let png: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
            0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
            0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
            0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let dir = std::env::temp_dir().join(format!("ludwie-set-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Glass Garden.ludwie");
        std::fs::write(&file, b"PK").unwrap();
        assert!(super::set_icon(&file, png), "a picture becomes its icon");
        // the Finder keeps a custom icon in the file's resource fork
        assert!(fork_len(&file) > 0 && custom_icon(&file), "the icon is kept with the file");
        assert!(!super::set_icon(&file, b"not a picture"), "bytes that are no picture are not");
        // written again without a cover, the file keeps the old icon (a write keeps its resource fork and the Finder's
        // flag), which clear_icon takes away
        std::fs::write(&file, b"PK again").unwrap();
        assert!(custom_icon(&file), "a write keeps the old icon");
        assert!(super::clear_icon(&file), "the icon is taken away");
        assert!(!custom_icon(&file), "and the file shows ludwie's icon again");
        assert!(fork_len(&file) < 1024, "with no picture left in its resource fork ({} bytes)", fork_len(&file));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// whether the Finder shows a custom icon for `file`: kHasCustomIcon (0x0400) in the Finder flags of its
    /// com.apple.FinderInfo, as `xattr` reads it
    fn custom_icon(file: &std::path::Path) -> bool {
        let out = std::process::Command::new("/usr/bin/xattr")
            .args(["-px", "com.apple.FinderInfo"])
            .arg(file)
            .output()
            .expect("xattr");
        let bytes: Vec<u8> = String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .filter_map(|h| u8::from_str_radix(h, 16).ok())
            .collect();
        bytes.get(8).is_some_and(|b| b & 0x04 != 0)
    }

    /// how many bytes the resource fork of `file` holds, where the Finder keeps a custom icon
    fn fork_len(file: &std::path::Path) -> u64 {
        std::fs::metadata(format!("{}/..namedfork/rsrc", file.display())).map_or(0, |m| m.len())
    }

    use std::path::PathBuf;

    use objc2::rc::Retained;
    use objc2::{ClassType, msg_send};
    use objc2_foundation::{NSAppleEventDescriptor, NSURL};

    use super::mac::{CORE_EVENTS, DIRECT_OBJECT, OPEN_DOCUMENTS, files};

    /// "open documents" as the Finder sends it, naming `paths`: in a list, or one alone
    fn opening(paths: &[&str], listed: bool) -> Retained<NSAppleEventDescriptor> {
        // SAFETY: `+ appleEventWithEventClass:(AEEventClass)eventClass eventID:(AEEventID)eventID
        // targetDescriptor:(NSAppleEventDescriptor *)target returnID:(AEReturnID)returnID
        // transactionID:(AETransactionID)transactionID`: two four-character codes, a target that may be nil, and a
        // 16-bit and a 32-bit signed integer (kAutoGenerateReturnID, kAnyTransactionID).
        let event: Retained<NSAppleEventDescriptor> = unsafe {
            msg_send![
                NSAppleEventDescriptor::class(),
                appleEventWithEventClass: CORE_EVENTS,
                eventID: OPEN_DOCUMENTS,
                targetDescriptor: None::<&NSAppleEventDescriptor>,
                returnID: -1i16,
                transactionID: 0i32
            ]
        };
        let file = |p: &str| NSAppleEventDescriptor::descriptorWithFileURL(&NSURL::from_file_path(p).expect("a path"));
        let named = if listed {
            let list = NSAppleEventDescriptor::listDescriptor();
            // index 0 puts each at the list's end
            paths.iter().for_each(|p| list.insertDescriptor_atIndex(&file(p), 0));
            list
        } else {
            file(paths[0])
        };
        // SAFETY: `- (void)setParamDescriptor:(NSAppleEventDescriptor *)descriptor forKeyword:(AEKeyword)keyword`.
        let _: () = unsafe { msg_send![&*event, setParamDescriptor: &*named, forKeyword: DIRECT_OBJECT] };
        event
    }

    #[test]
    fn opening_files_names_each_as_the_finder_sends_them() {
        let paths = ["/Users/someone/Music/Glass Garden.ludwie", "/Volumes/Drive/old songs/remix.ludwie"];
        let all: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        assert_eq!(files(&opening(&paths, true)), all);
        assert_eq!(files(&opening(&paths[..1], false)), all[..1]);
    }

    #[test]
    fn an_event_that_names_no_files_opens_none() {
        // SAFETY: as in `opening`.
        let event: Retained<NSAppleEventDescriptor> = unsafe {
            msg_send![
                NSAppleEventDescriptor::class(),
                appleEventWithEventClass: CORE_EVENTS,
                eventID: OPEN_DOCUMENTS,
                targetDescriptor: None::<&NSAppleEventDescriptor>,
                returnID: -1i16,
                transactionID: 0i32
            ]
        };
        assert!(files(&event).is_empty());
    }
}
