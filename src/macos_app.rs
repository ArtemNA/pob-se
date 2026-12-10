//! macOS delivers a clicked URL to the app bundle as an Apple Event, not as a
//! command-line argument. A minimal NSApplication receives it through
//! `application:openURLs:`, handles each link and quits.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSURL};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set as soon as a link arrives, so the idle timeout no longer applies: a
/// slow build site may take up to curl's 30 s.
static URL_ARRIVED: AtomicBool = AtomicBool::new(false);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PobSeAppDelegate"]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(application:openURLs:))]
        fn application_open_urls(&self, application: &NSApplication, urls: &NSArray<NSURL>) {
            URL_ARRIVED.store(true, Ordering::SeqCst);
            for url in urls.iter() {
                if let Some(s) = url.absoluteString() {
                    // Errors are shown to the user inside handle_link.
                    crate::handle_link(&s.to_string());
                }
            }
            application.terminate(None);
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Runs the event loop until a URL arrives, or quits after 20 s when the app
/// was opened without one (for example by a double click in Finder).
pub fn run() {
    let Some(mtm) = MainThreadMarker::new() else {
        crate::notify::error("Must run on the main thread.");
        return;
    };
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(20));
        if !URL_ARRIVED.load(Ordering::SeqCst) {
            std::process::exit(0);
        }
    });
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.run();
}
