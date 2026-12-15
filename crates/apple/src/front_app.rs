// SPDX-License-Identifier: Apache-2.0
//! Giving the front back to the app the user was in (ADR-0064 rule 8).
//!
//! macOS brings an app to the front when it opens a link to it, such as a
//! `schnipsle://new` link from a bookmarklet, and does so before the link
//! reaches the app. The quick entry panel that the link fills in is meant to
//! leave the user where they were, as it does when its shortcut opens it
//! (rule 6). [`watch_front_app`] follows which app becomes the active one,
//! [`note_link`] notes when a link came, and [`give_front_back`], when the
//! panel closes, hands the front back to the app that was active before
//! Schnipsle, if Schnipsle became active for the link and still is.

use std::cell::RefCell;
use std::io;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace,
    NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::NSNotification;

/// How far apart Schnipsle's becoming active and a link may be for the one
/// to count as caused by the other.
const LINK_ACTIVATES: Duration = Duration::from_secs(3);

/// What [`watch_front_app`] has seen, and when the last link came.
#[derive(Default)]
struct Front {
    /// The app other than Schnipsle that became active last.
    other: Option<Retained<NSRunningApplication>>,
    /// When Schnipsle last became active, and the app active before it.
    activated: Option<(Instant, Option<Retained<NSRunningApplication>>)>,
    /// When the last link came, until the panel closes.
    link: Option<Instant>,
}

thread_local! {
    static FRONT: RefCell<Front> = RefCell::new(Front::default());
    /// Kept for as long as the app runs.
    static OBSERVER: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SchnipsleFrontAppObserver"]
    struct Observer;

    impl Observer {
        #[unsafe(method(activated:))]
        fn activated(&self, notification: &NSNotification) {
            let Some(app) = activated_app(notification) else {
                return;
            };
            FRONT.with_borrow_mut(|front| {
                if app == NSRunningApplication::currentApplication() {
                    front.activated = Some((Instant::now(), front.other.clone()));
                } else {
                    front.other = Some(app);
                }
            });
        }
    }
);

/// The app a `NSWorkspaceDidActivateApplicationNotification` is about.
fn activated_app(notification: &NSNotification) -> Option<Retained<NSRunningApplication>> {
    let info = notification.userInfo()?;
    // SAFETY: a constant string AppKit defines.
    let key = unsafe { NSWorkspaceApplicationKey };
    info.objectForKey(key)?
        .downcast::<NSRunningApplication>()
        .ok()
}

/// Starts following which app becomes the active one. Call once, on the
/// main thread, when the app starts.
///
/// # Errors
/// Off the main thread.
pub fn watch_front_app() -> io::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| io::Error::other("watching the front app needs the main thread"))?;
    // The app in front while Schnipsle starts, such as the browser whose
    // link started it.
    let schnipsle = NSRunningApplication::currentApplication();
    let front = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .filter(|app| *app != schnipsle);
    FRONT.with_borrow_mut(|known| known.other = front);
    // SAFETY: `init` of `NSObject`, which the observer adds nothing to.
    let observer: Retained<Observer> = unsafe { msg_send![Observer::alloc(mtm), init] };
    // SAFETY: a constant string AppKit defines.
    let name = unsafe { NSWorkspaceDidActivateApplicationNotification };
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the observer answers `activated:`, which takes the
    // notification, and stays alive in `OBSERVER` as long as the app runs.
    unsafe {
        center.addObserver_selector_name_object(&observer, sel!(activated:), Some(name), None);
    }
    OBSERVER.with_borrow_mut(|kept| *kept = Some(observer));
    Ok(())
}

/// Notes that a link came now, for [`give_front_back`]. Call on the main
/// thread.
pub fn note_link() {
    FRONT.with_borrow_mut(|front| front.link = Some(Instant::now()));
}

/// When the panel a link opened closes: hands the front back to the app
/// that was active before Schnipsle, if Schnipsle became active for the
/// link and still is. Does nothing off the main thread, or without a link
/// since the panel last closed.
pub fn give_front_back() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some((link, (activated, before))) =
        FRONT.with_borrow_mut(|front| Some((front.link.take()?, front.activated.clone()?)))
    else {
        return;
    };
    let Some(before) = before else {
        return;
    };
    let schnipsle = NSApplication::sharedApplication(mtm);
    let apart = link.max(activated) - link.min(activated);
    if apart > LINK_ACTIVATES || !schnipsle.isActive() || before.isTerminated() {
        return;
    }
    schnipsle.yieldActivationToApplication(&before);
    before.activateFromApplication_options(
        &NSRunningApplication::currentApplication(),
        NSApplicationActivationOptions::empty(),
    );
}
