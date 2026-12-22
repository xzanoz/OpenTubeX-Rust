//! Application shell: routing and navigation frame.

use leptos::prelude::*;

/// Top-level screens, mirroring `src/renderer/router` route names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Subscriptions,
    SubscribedChannels,
    History,
    UserPlaylists,
    Search,
    Channel,
    Playlist,
    Watch,
    Settings,
    About,
}

#[component]
pub fn App() -> impl IntoView {
    let (screen, set_screen) = signal(Screen::Home);
    view! {
        <div class="app">
            <nav class="side-nav">
                <button on:click=move |_| set_screen.set(Screen::Home)>"Home"</button>
                <button on:click=move |_| set_screen.set(Screen::Subscriptions)>"Subscriptions"</button>
                <button on:click=move |_| set_screen.set(Screen::History)>"History"</button>
                <button on:click=move |_| set_screen.set(Screen::UserPlaylists)>"Playlists"</button>
                <button on:click=move |_| set_screen.set(Screen::Settings)>"Settings"</button>
            </nav>
            <main>
                {move || match screen.get() {
                    Screen::Home => view! { <crate::screens::home::Home/> }.into_any(),
                    _ => view! { <p>"Screen not ported yet"</p> }.into_any(),
                }}
            </main>
        </div>
    }
}
