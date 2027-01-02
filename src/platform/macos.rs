//! macOS.

use crate::app::{PlingDrawApp, SystemRequest};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationWillFinishLaunchingNotification};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject,
};
use std::cell::OnceCell;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Where programs keep what does not belong to a document.
pub(crate) fn state_directory() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join("Library/Application Support"))
}

/// The name on the clipboard for a media type.
pub(crate) fn clipboard_name(media_type: &'static str) -> &'static str {
    match media_type {
        "image/png" => "public.png",
        "image/svg+xml" => "public.svg-image",
        // As `packaging/macos/Info.plist` tells the system.
        crate::desktop_clipboard::DRAWFILE => "io.github.nixward.plingdraw.drawfile",
        other => other,
    }
}

pub(crate) fn can_choose_files() -> bool {
    true
}

// From `AppleEvents.h` and `AERegistry.h`.
const CORE_EVENTS: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const QUIT: u32 = u32::from_be_bytes(*b"quit");
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

struct Receiving {
    sender: Sender<SystemRequest>,
    /// Is there once the program has a window.
    ctx: OnceCell<egui::Context>,
}

define_class!(
    // SAFETY: `NSObject` has no rules for classes based on it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PlingDrawRequests"]
    #[ivars = Receiving]
    struct Handler;

    // SAFETY: the types are those that the system calls these with.
    impl Handler {
        /// Before this, `NSApplication` would put its own handlers in place of these.
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _notification: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            let handlers = [
                (sel!(openDocuments:withReplyEvent:), OPEN_DOCUMENTS),
                (sel!(quit:withReplyEvent:), QUIT),
            ];
            for (method, event) in handlers {
                // SAFETY: both methods are below, and take the two descriptors.
                unsafe {
                    manager.setEventHandler_andSelector_forEventClass_andEventID(
                        self,
                        method,
                        CORE_EVENTS,
                        event,
                    );
                }
            }
        }

        #[unsafe(method(openDocuments:withReplyEvent:))]
        fn open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let Some(files) = event.paramDescriptorForKeyword(DIRECT_OBJECT) else {
                return;
            };
            // They are counted from 1.
            for index in 1..=files.numberOfItems() {
                let file = files.descriptorAtIndex(index);
                let path = file.and_then(|file| file.fileURLValue()?.path());
                if let Some(path) = path {
                    self.send(SystemRequest::Open(path.to_string().into()));
                }
            }
        }

        /// From the Dock, or when the user logs out.
        #[unsafe(method(quit:withReplyEvent:))]
        fn quit_event(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            self.send(SystemRequest::Quit);
        }

        /// From the menu.
        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            self.send(SystemRequest::Quit);
        }
    }
);

impl Handler {
    fn listen(thread: MainThreadMarker, sender: Sender<SystemRequest>) -> Retained<Self> {
        let ctx = OnceCell::new();
        let handler = Self::alloc(thread).set_ivars(Receiving { sender, ctx });
        // SAFETY: this is how an `NSObject` is made.
        let handler: Retained<Self> = unsafe { msg_send![super(handler), init] };
        // SAFETY: the method is above, and takes a notification.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &handler,
                sel!(willFinishLaunching:),
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
            );
        }
        handler
    }

    fn send(&self, request: SystemRequest) {
        // Nobody is waiting if the program is ending.
        let _ = self.ivars().sender.send(request);
        if let Some(ctx) = self.ivars().ctx.get() {
            ctx.request_repaint();
        }
    }
}

/// Receives what the system asks the program to do while it runs. macOS opens files in this way,
/// also the one that the program is started for.
pub struct Desktop(Option<(Retained<Handler>, Receiver<SystemRequest>)>);

impl Desktop {
    /// Starts to listen. Call this on the main thread, before there is a window.
    ///
    /// winit has a delegate of its own for the application, which does not handle any of this.
    pub fn prepare() -> Self {
        Self(MainThreadMarker::new().map(|thread| {
            let (sender, requests) = channel();
            (Handler::listen(thread, sender), requests)
        }))
    }

    /// Gives the requests to the app, and wakes its window up for each one.
    pub fn connect(&mut self, ctx: &egui::Context, app: &mut PlingDrawApp) {
        let Some((handler, requests)) = self.0.take() else {
            return;
        };
        let _ = handler.ivars().ctx.set(ctx.clone());
        ask_before_quitting(&handler);
        // The system keeps using it, but does not own it.
        std::mem::forget(handler);
        app.set_requests(requests);
    }

    pub fn prepare_window(&self, command: &mut Command) {
        super::unix::detach(command);
    }
}

/// Quit in the menu that winit makes, which is also Cmd+Q, would end the program without asking
/// about changes that are not saved.
fn ask_before_quitting(handler: &Handler) {
    let Some(thread) = MainThreadMarker::new() else {
        return;
    };
    let bar = NSApplication::sharedApplication(thread).mainMenu();
    let Some(menu) = bar.and_then(|bar| bar.itemAtIndex(0)?.submenu()) else {
        return;
    };
    for item in menu.itemArray() {
        if item.action() == Some(sel!(terminate:)) {
            // SAFETY: the handler has this method, and is never freed.
            unsafe {
                item.setTarget(Some(handler));
                item.setAction(Some(sel!(quit:)));
            }
        }
    }
}
