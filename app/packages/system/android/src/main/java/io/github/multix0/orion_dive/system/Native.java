package io.github.multix0.orion_dive.system;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.util.Log;

/** The side of the program that is written in Rust. What it cannot ask Android itself, it hears from here. */
final class Native {
    private static boolean loaded;

    private Native() {}

    /** Gives it the application, for the name servers and the devices of the sound. */
    static native void start(Context application);

    /** The phone has moved to another network. */
    static native void network();

    /** Without the library the window still opens and says what is missing. */
    static synchronized void load(Context application) {
        if (loaded) return;
        try {
            System.loadLibrary("orion_dive");
        } catch (UnsatisfiedLinkError e) {
            Log.e("orion-dive", "the library is not in this package", e);
            return;
        }
        loaded = true;
        start(application);
        application.getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
            @Override
            public void onLinkPropertiesChanged(Network network, LinkProperties how) {
                network();
            }

            @Override
            public void onLost(Network network) {
                network();
            }
        });
    }
}
