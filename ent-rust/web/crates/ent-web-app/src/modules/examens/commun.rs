//! Éléments communs aux écrans des examens : garde « personnel » et boîte de dialogue à motif.

use ent_web_ui::{AccesRefuse, Bouton, Dialogue, EnTetePage, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les examens sont une affaire du personnel : le serveur décide du reste (droit `examens.*`, 403 dit à l'écran).
#[component]
pub fn GardeExamens(
    titre: &'static str,
    #[prop(optional, into)] sous_titre: Option<String>,
    children: ChildrenFn,
) -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! {
                <EnTetePage titre=titre.to_string()/>
                <Squelette lignes=4 libelle="Chargement…"/>
            }.into_any(),
            Some(Err(e)) => view! {
                <EnTetePage titre=titre.to_string()/>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/>
            }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! {
                <EnTetePage titre=titre.to_string()/>
                <AccesRefuse message="Cet écran est réservé au personnel de l'établissement."/>
            }.into_any(),
            Some(Ok(_)) => view! {
                <EnTetePage titre=titre.to_string() sous_titre=sous_titre.clone().unwrap_or_default()/>
                {children()}
            }.into_any(),
        }}
    }
}

/// Boîte de dialogue qui demande un motif écrit avant une action irréversible. Un titre de `Dialogue` est statique :
/// une instance par action. `on_confirmer` reçoit le motif **déjà contrôlé** par `controle`.
#[component]
pub fn DialogueMotif(
    ouvert: RwSignal<bool>,
    #[prop(into)] id: String,
    #[prop(into)] titre: String,
    #[prop(into)] message: String,
    #[prop(into)] libelle_confirmer: String,
    controle: fn(&str) -> Result<String, String>,
    on_confirmer: Callback<String>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ = format!("{id}-motif");
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match controle(&motif.get_untracked()) {
            Ok(m) => {
                erreur.set(None);
                motif.set(String::new());
                ouvert.set(false);
                on_confirmer.run(m);
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre=titre id=id>
            <form on:submit=soumettre novalidate=true>
                <p>{message}</p>
                <ZoneTexte id=champ libelle="Motif" valeur=motif requis=true erreur=erreur
                    aide="Le motif est conservé dans l'historique."/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true>{libelle_confirmer}</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
