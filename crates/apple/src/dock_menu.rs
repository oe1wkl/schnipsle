// SPDX-License-Identifier: Apache-2.0
//! The app's own items in the Dock icon's menu, such as Quick Entry…
//! (ADR-0064 rule 6).
//!
//! `AppKit` asks the app delegate's `applicationDockMenu:` for the items it
//! puts above the system's own (Options, Show All Windows, Hide, Quit). The
//! delegate of a Tauri app is tao's, which has none, so [`set_dock_menu`]
//! adds it to that class, as [`crate::ask_before_terminating`] adds
//! `applicationShouldTerminate:`. Each item sends its action to a small
//! target object, which calls back with the item's id.

use std::cell::RefCell;
use std::ffi::CString;
use std::io;

use objc2::encode::Encode;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, NSObject, Sel};
use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, ffi, msg_send, sel,
};
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
use objc2_foundation::{NSInteger, NSString};

/// The items' ids, by their tags, and what a choice calls.
struct Items {
    ids: Vec<String>,
    chosen: Box<dyn Fn(&str)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SchnipsleDockMenuTarget"]
    #[ivars = Items]
    struct Target;

    impl Target {
        #[unsafe(method(chosen:))]
        fn chosen(&self, item: Option<&NSMenuItem>) {
            let items = self.ivars();
            let id = item
                .and_then(|item| usize::try_from(item.tag()).ok())
                .and_then(|tag| items.ids.get(tag));
            if let Some(id) = id {
                (items.chosen)(id);
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, items: Items) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(items);
        // SAFETY: `init` of `NSObject`, on an allocated instance.
        unsafe { msg_send![super(this), init] }
    }
}

thread_local! {
    /// The menu and its items' target, alive for the app's lifetime: AppKit
    /// is handed the menu without taking ownership, and items only point to
    /// their target.
    static MENU: RefCell<Option<(Retained<NSMenu>, Retained<Target>)>> = const { RefCell::new(None) };
}

/// The signature of `applicationDockMenu:`.
type Method = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> *mut NSMenu;

/// `-[delegate applicationDockMenu:]`: the menu, owned by [`MENU`].
extern "C-unwind" fn dock_menu(
    _this: &AnyObject,
    _cmd: Sel,
    _sender: *mut AnyObject,
) -> *mut NSMenu {
    MENU.with_borrow(|menu| {
        menu.as_ref().map_or(std::ptr::null_mut(), |(menu, _)| {
            Retained::as_ptr(menu).cast_mut()
        })
    })
}

/// Puts `items`, as `(id, title)`, into the Dock icon's menu; choosing one
/// calls `chosen` with its id, on the main thread. A second call replaces
/// the items. Call on the main thread after the app delegate is set (in
/// Tauri, in `setup`).
///
/// # Errors
/// If not on the main thread, if the app has no delegate, or if the delegate
/// makes a Dock menu of its own.
pub fn set_dock_menu(items: &[(&str, &str)], chosen: impl Fn(&str) + 'static) -> io::Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| io::Error::other("The Dock menu can only be set from the main thread"))?;
    let installed = MENU.with_borrow(Option::is_some);
    if !installed {
        add_method(mtm)?;
    }
    let target = Target::new(
        mtm,
        Items {
            ids: items.iter().map(|(id, _)| (*id).to_owned()).collect(),
            chosen: Box::new(chosen),
        },
    );
    let menu = NSMenu::new(mtm);
    for (tag, (_, title)) in items.iter().enumerate() {
        // SAFETY: `chosen:` is a method of `Target`, the item's target.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(chosen:)),
                &NSString::new(),
            )
        };
        item.setTag(NSInteger::try_from(tag).map_err(io::Error::other)?);
        let target: &AnyObject = target.as_ref();
        // SAFETY: the item only points to its target; `MENU` keeps the
        // target alive as long as the menu, for the app's lifetime.
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    MENU.with_borrow_mut(|slot| *slot = Some((menu, target)));
    Ok(())
}

/// Adds `applicationDockMenu:` to the app delegate's class.
fn add_method(mtm: MainThreadMarker) -> io::Result<()> {
    let app = NSApplication::sharedApplication(mtm);
    let delegate = app
        .delegate()
        .ok_or_else(|| io::Error::other("The app has no delegate to give a Dock menu"))?;
    let class = AsRef::<AnyObject>::as_ref(&*delegate).class();
    let selector = sel!(applicationDockMenu:);
    if class.instance_method(selector).is_some() {
        return Err(io::Error::other("The app delegate makes its own Dock menu"));
    }
    let types = CString::new(format!(
        "{}{}{}{}",
        <*mut NSMenu>::ENCODING,
        <&AnyObject>::ENCODING,
        Sel::ENCODING,
        <*mut AnyObject>::ENCODING,
    ))
    .map_err(io::Error::other)?;
    let method: Method = dock_menu;
    // SAFETY: both are function pointers of the same size. The runtime calls an
    // `Imp` with the arguments of the method it is added as, so the
    // argument-less `Imp` type is how a method is meant to be passed; it is
    // only called as `applicationDockMenu:`, whose signature `method` has.
    let imp = unsafe { std::mem::transmute::<Method, Imp>(method) };
    // SAFETY: `imp` has the signature that `types` spells out, the one AppKit
    // calls `applicationDockMenu:` with (`self`, `_cmd`, the `NSApplication`;
    // returns an `NSMenu` the caller does not own). `class` is a registered
    // class, which may get methods added; `types` lives until the call
    // returns, and the runtime copies it.
    let added = unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            selector,
            imp,
            types.as_ptr(),
        )
    };
    if added.as_bool() {
        Ok(())
    } else {
        Err(io::Error::other("The Dock menu could not be added"))
    }
}
