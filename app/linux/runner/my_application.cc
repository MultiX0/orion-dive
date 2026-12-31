#include "my_application.h"

#include <flutter_linux/flutter_linux.h>
#ifdef GDK_WINDOWING_X11
#include <gdk/gdkx.h>
#endif

#include "awake.h"
#include "flutter/generated_plugin_registrant.h"

struct _MyApplication {
  GtkApplication parent_instance;
  char** dart_entrypoint_arguments;
  // The open window. Null again as soon as it is closed.
  FlView* view;
  // Hears what the package orion_dive_system asks of the system.
  FlMethodChannel* system;
  // A device is open, so the screen stays on.
  gboolean awake;
};

G_DEFINE_TYPE(MyApplication, my_application, GTK_TYPE_APPLICATION)

// Called when first Flutter frame received.
static void first_frame_cb(MyApplication* self, FlView* view) {
  GtkWidget* window = gtk_widget_get_toplevel(GTK_WIDGET(view));
  gtk_widget_show(window);
  // A device that is opened at the start asks before there is a window.
  if (self->awake) stay_awake(GTK_WINDOW(window), TRUE);
}

static void system_call_cb(FlMethodChannel* channel,
                           FlMethodCall* call,
                           gpointer data) {
  MyApplication* self = MY_APPLICATION(data);
  FlValue* on = fl_method_call_get_args(call);
  if (g_strcmp0(fl_method_call_get_name(call), "awake") != 0 ||
      on == nullptr || fl_value_get_type(on) != FL_VALUE_TYPE_BOOL ||
      self->view == nullptr) {
    fl_method_call_respond_not_implemented(call, nullptr);
    return;
  }
  self->awake = fl_value_get_bool(on);
  GtkWidget* window = gtk_widget_get_toplevel(GTK_WIDGET(self->view));
  g_autoptr(FlValue) done = fl_value_new_bool(
      !gtk_widget_get_mapped(window) ||
      stay_awake(GTK_WINDOW(window), self->awake));
  fl_method_call_respond_success(call, done, nullptr);
}

// The screen of a handheld, where the program takes all of it. Wayland names no
// primary monitor, a handheld has only one anyway.
static gboolean on_small_screen(GtkWindow* window) {
  GdkDisplay* display = gtk_widget_get_display(GTK_WIDGET(window));
  GdkMonitor* monitor = gdk_display_get_primary_monitor(display);
  if (monitor == nullptr) monitor = gdk_display_get_monitor(display, 0);
  if (monitor == nullptr) return FALSE;
  GdkRectangle area;
  gdk_monitor_get_geometry(monitor, &area);
  return area.height <= 600;
}

// Brings the open window to the front.
static void my_application_present(MyApplication* self) {
  gtk_window_present(
      GTK_WINDOW(gtk_widget_get_toplevel(GTK_WIDGET(self->view))));
}

// Implements GApplication::activate.
static void my_application_activate(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);
  // A second start.
  if (self->view != nullptr) {
    my_application_present(self);
    return;
  }

  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));

  // Use a header bar when running in GNOME as this is the common style used
  // by applications and is the setup most users will be using (e.g. Ubuntu
  // desktop).
  // If running on X and not using GNOME then just use a traditional title bar
  // in case the window manager does more exotic layout, e.g. tiling.
  // If running on Wayland assume the header bar will work (may need changing
  // if future cases occur).
  gboolean use_header_bar = TRUE;
#ifdef GDK_WINDOWING_X11
  GdkScreen* screen = gtk_window_get_screen(window);
  if (GDK_IS_X11_SCREEN(screen)) {
    const gchar* wm_name = gdk_x11_screen_get_window_manager_name(screen);
    if (g_strcmp0(wm_name, "GNOME Shell") != 0) {
      use_header_bar = FALSE;
    }
  }
#endif
  const gboolean small = on_small_screen(window);
  if (use_header_bar && !small) {
    GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
    gtk_widget_show(GTK_WIDGET(header_bar));
    gtk_header_bar_set_title(header_bar, "Orion Dive");
    gtk_header_bar_set_show_close_button(header_bar, TRUE);
    gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));
  } else {
    gtk_window_set_title(window, "Orion Dive");
  }

  gtk_window_set_default_size(window, 1280, 800);
  if (small) {
    gtk_window_fullscreen(window);
  } else {
    GdkGeometry least = {};
    least.min_width = 480;
    least.min_height = 400;
    gtk_window_set_geometry_hints(window, nullptr, &least, GDK_HINT_MIN_SIZE);
  }

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
  GdkRGBA background_color;
  // The ground of the program, so that the first frame does not flash.
  gdk_rgba_parse(&background_color, "#09090B");
  fl_view_set_background_color(view, &background_color);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));
  g_set_weak_pointer(&self->view, view);

  // Show the window when Flutter renders.
  // Requires the view to be realized so we can start rendering.
  g_signal_connect_swapped(view, "first-frame", G_CALLBACK(first_frame_cb),
                           self);
  gtk_widget_realize(GTK_WIDGET(view));

  fl_register_plugins(FL_PLUGIN_REGISTRY(view));
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  g_clear_object(&self->system);
  self->system = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)),
      "orion_dive/system", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(self->system, system_call_cb, self,
                                            nullptr);

  gtk_widget_grab_focus(GTK_WIDGET(view));
}

// Implements GApplication::open. The system has opened a link of ours, such as
// orion-dive://pair/K7QF2MXD.
static void my_application_open(GApplication* application,
                                GFile** files,
                                gint count,
                                const gchar* hint) {
  MyApplication* self = MY_APPLICATION(application);
  if (count < 1) return;
  g_autofree gchar* link = g_file_get_uri(files[0]);

  if (self->view == nullptr) {
    g_strfreev(self->dart_entrypoint_arguments);
    self->dart_entrypoint_arguments = g_new0(gchar*, 2);
    self->dart_entrypoint_arguments[0] = g_strdup(link);
    my_application_activate(application);
    return;
  }

  my_application_present(self);
  // The program hears it the way Android tells it.
  g_autoptr(FlValue) where = fl_value_new_map();
  fl_value_set_string_take(where, "location", fl_value_new_string(link));
  fl_value_set_string_take(where, "state", fl_value_new_null());
  g_autoptr(FlValue) call = fl_value_new_map();
  fl_value_set_string_take(call, "method",
                           fl_value_new_string("pushRouteInformation"));
  fl_value_set_string(call, "args", where);
  g_autoptr(FlJsonMessageCodec) codec = fl_json_message_codec_new();
  g_autofree gchar* text =
      fl_json_message_codec_encode(codec, call, nullptr);
  if (text == nullptr) return;
  g_autoptr(GBytes) bytes = g_bytes_new(text, strlen(text));
  fl_binary_messenger_send_on_channel(
      fl_engine_get_binary_messenger(fl_view_get_engine(self->view)),
      "flutter/navigation", bytes, nullptr, nullptr, nullptr);
}

// Implements GApplication::local_command_line.
static gboolean my_application_local_command_line(GApplication* application,
                                                  gchar*** arguments,
                                                  int* exit_status) {
  MyApplication* self = MY_APPLICATION(application);
  // Strip out the first argument as it is the binary name.
  self->dart_entrypoint_arguments = g_strdupv(*arguments + 1);

  g_autoptr(GError) error = nullptr;
  if (!g_application_register(application, nullptr, &error)) {
    g_warning("Failed to register: %s", error->message);
    *exit_status = 1;
    return TRUE;
  }

  const gchar* link = (*arguments)[1];
  if (link != nullptr && g_str_has_prefix(link, "orion-dive:")) {
    g_autoptr(GFile) file = g_file_new_for_uri(link);
    GFile* files[] = {file};
    g_application_open(application, files, 1, "");
  } else {
    g_application_activate(application);
  }
  *exit_status = 0;

  return TRUE;
}

// Implements GApplication::startup.
static void my_application_startup(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application startup.

  G_APPLICATION_CLASS(my_application_parent_class)->startup(application);
}

// Implements GApplication::shutdown.
static void my_application_shutdown(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application shutdown.

  G_APPLICATION_CLASS(my_application_parent_class)->shutdown(application);
}

// Implements GObject::dispose.
static void my_application_dispose(GObject* object) {
  MyApplication* self = MY_APPLICATION(object);
  g_clear_pointer(&self->dart_entrypoint_arguments, g_strfreev);
  g_clear_object(&self->system);
  g_clear_weak_pointer(&self->view);
  G_OBJECT_CLASS(my_application_parent_class)->dispose(object);
}

static void my_application_class_init(MyApplicationClass* klass) {
  G_APPLICATION_CLASS(klass)->activate = my_application_activate;
  G_APPLICATION_CLASS(klass)->open = my_application_open;
  G_APPLICATION_CLASS(klass)->local_command_line =
      my_application_local_command_line;
  G_APPLICATION_CLASS(klass)->startup = my_application_startup;
  G_APPLICATION_CLASS(klass)->shutdown = my_application_shutdown;
  G_OBJECT_CLASS(klass)->dispose = my_application_dispose;
}

static void my_application_init(MyApplication* self) {}

MyApplication* my_application_new() {
  // Set the program name to the application ID, which helps various systems
  // like GTK and desktop environments map this running application to its
  // corresponding .desktop file. This ensures better integration by allowing
  // the application to be recognized beyond its binary name.
  g_set_prgname(APPLICATION_ID);

  return MY_APPLICATION(g_object_new(my_application_get_type(),
                                     "application-id", APPLICATION_ID, "flags",
                                     G_APPLICATION_HANDLES_OPEN, nullptr));
}
