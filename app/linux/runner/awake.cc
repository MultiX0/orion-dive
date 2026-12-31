#include "awake.h"

#ifdef GDK_WINDOWING_WAYLAND
#include <gdk/gdkwayland.h>

#include "idle-inhibit-unstable-v1-client-protocol.h"

static void global_cb(void* data,
                      wl_registry* registry,
                      uint32_t name,
                      const char* interface,
                      uint32_t version) {
  if (g_strcmp0(interface, zwp_idle_inhibit_manager_v1_interface.name) != 0) {
    return;
  }
  *static_cast<zwp_idle_inhibit_manager_v1**>(data) =
      static_cast<zwp_idle_inhibit_manager_v1*>(wl_registry_bind(
          registry, name, &zwp_idle_inhibit_manager_v1_interface, 1));
}

static void global_remove_cb(void* data, wl_registry* registry, uint32_t name) {
}

// The part of the compositor that keeps the screen on, null where it has none.
// It answers on a queue of its own, so that nothing that is meant for GTK is
// handled in between.
static zwp_idle_inhibit_manager_v1* find_manager(wl_display* display) {
  static const wl_registry_listener listener = {global_cb, global_remove_cb};
  zwp_idle_inhibit_manager_v1* manager = nullptr;
  wl_event_queue* queue = wl_display_create_queue(display);
  void* wrapper = wl_proxy_create_wrapper(display);
  wl_proxy_set_queue(static_cast<wl_proxy*>(wrapper), queue);
  wl_registry* registry =
      wl_display_get_registry(static_cast<wl_display*>(wrapper));
  wl_proxy_wrapper_destroy(wrapper);
  wl_registry_add_listener(registry, &listener, &manager);
  wl_display_roundtrip_queue(display, queue);
  wl_registry_destroy(registry);
  if (manager != nullptr) {
    wl_proxy_set_queue(reinterpret_cast<wl_proxy*>(manager), nullptr);
  }
  wl_event_queue_destroy(queue);
  return manager;
}

// Holds for as long as the window is to be seen. The compositor knows that
// best: GTK is not told on Wayland when a window is minimised.
static zwp_idle_inhibitor_v1* inhibitor = nullptr;

static gboolean ask_compositor(GtkWindow* window) {
  GdkDisplay* display = gtk_widget_get_display(GTK_WIDGET(window));
  if (!GDK_IS_WAYLAND_DISPLAY(display)) return FALSE;
  static zwp_idle_inhibit_manager_v1* manager =
      find_manager(gdk_wayland_display_get_wl_display(display));
  if (manager == nullptr) return FALSE;
  inhibitor = zwp_idle_inhibit_manager_v1_create_inhibitor(
      manager, gdk_wayland_window_get_wl_surface(
                   gtk_widget_get_window(GTK_WIDGET(window))));
  return TRUE;
}
#endif

gboolean stay_awake(GtkWindow* window, gboolean on) {
  static guint cookie = 0;
  GtkApplication* application = gtk_window_get_application(window);
#ifdef GDK_WINDOWING_WAYLAND
  g_clear_pointer(&inhibitor, zwp_idle_inhibitor_v1_destroy);
#endif
  if (cookie != 0) gtk_application_uninhibit(application, cookie);
  cookie = 0;
  if (!on) return TRUE;
#ifdef GDK_WINDOWING_WAYLAND
  if (ask_compositor(window)) return TRUE;
#endif
  cookie = gtk_application_inhibit(
      application, window, GTK_APPLICATION_INHIBIT_IDLE, "A device is open");
  return cookie != 0;
}
