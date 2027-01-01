//! Choix du foyer payeur, commun aux écrans d'encaissement (`/web/reglements`, `/web/porte-monnaie`, `/web/attestations`).
//! La comptabilité a la liste des comptes ; le secrétariat ne l'a pas (`facturation.guichet` seulement) : il passe par le guichet,
//! payeur présent ou authentifié, **un** compte à la fois. Le serveur n'ouvre ensuite que ce compte, pour une durée limitée.

use ent_web_api::finances_comptes_types::GuichetPayeurDto;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{foyers_des_comptes, valider_recherche, PREUVES};
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les foyers que l'écran peut servir. `guichet` : un seul foyer, celui du payeur qui se présente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoyersPayeurs {
    pub foyers: Vec<(Uuid, String)>,
    pub guichet: bool,
}

impl FoyersPayeurs {
    /// Foyer choisi d'office : au guichet il n'y en a qu'un.
    pub fn initial(&self) -> String {
        match self.foyers.first() {
            Some(f) if self.guichet => f.0.to_string(),
            _ => String::new(),
        }
    }

    pub fn options(&self) -> Vec<(String, String)> {
        std::iter::once((String::new(), "Choisir le foyer…".to_string()))
            .chain(self.foyers.iter().map(|f| (f.0.to_string(), f.1.clone())))
            .collect()
    }
}

/// Liste « Foyer » des formulaires de la comptabilité (recouvrement, plans, dossiers) : on choisit un nom, jamais un identifiant.
#[component]
pub fn SelectionFoyer(#[prop(into)] id: String, valeur: RwSignal<String>) -> impl IntoView {
    let id = StoredValue::new(id);
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    view! {
        {move || match comptes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des foyers…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let c = FoyersPayeurs { foyers: foyers_des_comptes(l), guichet: false };
                view! { <Selection id=id.get_value() libelle="Foyer".to_string() valeur=valeur options=c.options() requis=true/> }.into_any()
            }
        }}
    }
}

#[component]
pub fn ComptesPayeurs(rendu: Callback<FoyersPayeurs, AnyView>) -> impl IntoView {
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    view! {
        {move || match comptes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des comptes…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AuGuichet rendu=rendu/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
            Some(Ok(l)) => rendu.run(FoyersPayeurs { foyers: foyers_des_comptes(l), guichet: false }),
        }}
    }
}

/// Recherche du payeur présent, puis ouverture de son seul compte (journalisées et comptées, comme au guichet financier).
#[component]
fn AuGuichet(rendu: Callback<FoyersPayeurs, AnyView>) -> impl IntoView {
    let preuve = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let refus = RwSignal::new(false);
    let en_cours = RwSignal::new(false);
    let resultats = RwSignal::new(None::<Vec<GuichetPayeurDto>>);
    let ouvert = RwSignal::new(None::<(Uuid, String)>);

    let traiter = move |e: ApiError| match e {
        ApiError::Interdit(_) => refus.set(true),
        autre => erreur.set(Some(message_echec(autre))),
    };
    let preuve_choisie = move || {
        let p = preuve.get_untracked();
        if p.is_empty() {
            erreur.set(Some(
                "Indiquez d'abord comment le payeur est identifié.".to_string(),
            ));
            return None;
        }
        erreur.set(None);
        Some(p)
    };
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let Some(p) = preuve_choisie() else { return };
        let (n, pr) = match valider_recherche(&nom.get_untracked(), &prenom.get_untracked()) {
            Ok(v) => v,
            Err(m) => return erreur.set(Some(m)),
        };
        en_cours.set(true);
        spawn_local(async move {
            match session::client().guichet_rechercher(&n, &pr, &p).await {
                Ok(l) => resultats.set(Some(l)),
                Err(e) => traiter(e),
            }
            en_cours.set(false);
        });
    };
    let ouvrir = Callback::new(move |id: Uuid| {
        if en_cours.get_untracked() {
            return;
        }
        let Some(p) = preuve_choisie() else { return };
        en_cours.set(true);
        spawn_local(async move {
            match session::client()
                .guichet_compte(id, &p, &motif.get_untracked())
                .await
            {
                Ok(c) => ouvert.set(Some((c.foyer_id, c.libelle))),
                Err(e) => traiter(e),
            }
            en_cours.set(false);
        });
    });
    let autre_payeur = Callback::new(move |_: ()| {
        nom.set(String::new());
        prenom.set(String::new());
        preuve.set(String::new());
        resultats.set(None);
        ouvert.set(None);
    });
    let recherche = move || {
        let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
            .chain(
                PREUVES
                    .iter()
                    .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
            )
            .collect();
        view! {
            <section class="pile carte" aria-labelledby="cpg-titre">
                <h2 id="cpg-titre" class="vs-section-titre">"Payeur présent"</h2>
                <Alerte niveau=Niveau::Info titre="Un seul compte à la fois">
                    "Sans preuve d'identité, aucun compte n'est ouvert. Chaque recherche et chaque ouverture est enregistrée et compte dans votre quota du jour."
                </Alerte>
                <form class="pile" on:submit=chercher novalidate=true>
                    <Selection id="cpg-preuve" libelle="Comment le payeur est-il identifié ?" valeur=preuve options=options requis=true/>
                    <ChampTexte id="cpg-nom" libelle="Nom complet du payeur" valeur=nom requis=true autocomplete="off"/>
                    <ChampTexte id="cpg-prenom" libelle="Prénom complet du payeur" valeur=prenom requis=true autocomplete="off"/>
                    <ChampTexte id="cpg-motif" libelle="Motif (seulement pour un compte protégé)" valeur=motif autocomplete="off"/>
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Chercher"</Bouton>
                </form>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || resultats.get().map(|l| if l.is_empty() {
                    view! { <EtatVide titre="Aucun compte trouvé" message="Aucun compte payeur ne correspond à ce nom et ce prénom. Vérifiez l'orthographe."/> }.into_any()
                } else {
                    l.into_iter().map(|r| {
                        let id = r.compte_id;
                        view! {
                            <p class="rangee">
                                <strong>{r.libelle.clone()}</strong>
                                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Ouvrir le compte {}", r.libelle)
                                    on_click=Callback::new(move |_| ouvrir.run(id))>"Ouvrir le compte"</Bouton>
                            </p>
                        }
                    }).collect_view().into_any()
                })}
            </section>
        }
    };
    view! {
        {move || match (refus.get(), ouvert.get()) {
            (true, _) => view! { <AccesRefuse message="Les comptes payeurs ne sont pas ouverts à votre profil."/> }.into_any(),
            (false, None) => recherche().into_any(),
            (false, Some((foyer, libelle))) => view! {
                <section class="pile carte" aria-label="Payeur présent">
                    <p>"Compte ouvert : "<strong>{libelle.clone()}</strong></p>
                    <Bouton variante=Variante::Secondaire on_click=autre_payeur>"Autre payeur"</Bouton>
                </section>
                {rendu.run(FoyersPayeurs { foyers: vec![(foyer, libelle)], guichet: true })}
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_guichet_le_seul_foyer_est_choisi_d_office() {
        let f = Uuid::from_u128(7);
        let mut c = FoyersPayeurs {
            foyers: vec![(f, "M. Martin".to_string())],
            guichet: true,
        };
        assert_eq!(c.initial(), f.to_string());
        assert_eq!(c.options().len(), 2);
        c.guichet = false;
        assert_eq!(c.initial(), "", "la comptabilité choisit elle-même");
    }
}
