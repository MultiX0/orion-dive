#ifndef RUNNER_AWAKE_H_
#define RUNNER_AWAKE_H_

#include <gtk/gtk.h>

// Keeps the screen on for as long as |window| is to be seen, or lets it go dark
// again. The window has to be on the screen. Returns whether the desktop does
// it.
gboolean stay_awake(GtkWindow* window, gboolean on);

#endif  // RUNNER_AWAKE_H_
