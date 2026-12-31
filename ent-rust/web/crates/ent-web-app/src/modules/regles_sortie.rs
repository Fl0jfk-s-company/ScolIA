//! **Règles de sortie par niveau et par régime** (`/web/portail/regles`, `sorties.gerer`) : ce que les familles
//! peuvent autoriser (matin, midi, soir) et les cas où elles ne choisissent pas. Sans règle, tout reste au choix
//! de la famille. Le serveur applique les règles à la saisie des familles et au portail.

use ent_web_api::{ApiError, RegleSortieNiveau, RegleSortieRegime};
use ent_web_ui::{AccesRefuse, Bouton, Case, EnTetePage, LienBouton, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Niveaux toujours proposés, sous la forme que le serveur déduit d'un nom de classe.
const NIVEAUX: [&str; 7] = ["6e", "5e", "4e", "3e", "2nde", "1re", "Tle"];

const REGIMES: [(&str, &str); 3] = [
    ("EXT", "Externes"),
    ("DP", "Demi-pensionnaires"),
    ("INT", "Internes"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Creneaux {
    matin: bool,
    midi: bool,
    soir: bool,
    interdit: bool,
}

/// Sans règle enregistrée, la famille choisit librement.
const LIBRE: Creneaux = Creneaux {
    matin: true,
    midi: true,
    soir: true,
    interdit: false,
};

/// L'écriture que le serveur garde : « 6ème » et « 6e », « 2de » et « 2nde » sont un seul niveau.
fn forme(niveau: &str) -> String {
    let n = niveau.trim().to_lowercase().replace('è', "e");
    match n.as_str() {
        "6" | "6eme" => "6e",
        "5" | "5eme" => "5e",
        "4" | "4eme" => "4e",
        "3" | "3eme" => "3e",
        "2de" | "2e" | "seconde" => "2nde",
        "1ere" | "1e" | "premiere" => "1re",
        "terminale" | "term" => "tle",
        autre => autre,
    }
    .to_string()
}

/// Les niveaux nationaux, puis ceux de l'établissement qui n'y sont pas, puis ceux qui ont déjà une règle.
fn lignes_niveau(connus: &[String], regles: &[RegleSortieNiveau]) -> Vec<(String, Creneaux, bool)> {
    let mut cles: Vec<String> = NIVEAUX.iter().map(|n| n.to_string()).collect();
    for n in connus.iter().chain(regles.iter().map(|r| &r.niveau)) {
        let n = n.trim();
        if !n.is_empty() && !cles.iter().any(|c| forme(c) == forme(n)) {
            cles.push(n.to_string());
        }
    }
    cles.into_iter()
        .map(|c| {
            let r = regles.iter().find(|r| forme(&r.niveau) == forme(&c));
            let creneaux = r.map_or(LIBRE, |r| Creneaux {
                matin: r.matin_autorise,
                midi: r.midi_autorise,
                soir: r.soir_autorise,
                interdit: r.choix_parent_interdit,
            });
            (c, creneaux, r.is_some())
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cible {
    Niveau(String),
    Regime(&'static str),
}

async fn enregistrer(cible: Cible, c: Creneaux) -> Result<(), ApiError> {
    let client = session::client();
    match cible {
        Cible::Niveau(niveau) => {
            client
                .enregistrer_regle_sortie_niveau(&RegleSortieNiveau {
                    niveau,
                    matin_autorise: c.matin,
                    midi_autorise: c.midi,
                    soir_autorise: c.soir,
                    choix_parent_interdit: c.interdit,
                })
                .await
        }
        Cible::Regime(regime) => {
            client
                .enregistrer_regle_sortie_regime(&RegleSortieRegime {
                    regime: regime.to_string(),
                    matin_autorise: c.matin,
                    midi_autorise: c.midi,
                    soir_autorise: c.soir,
                    choix_parent_interdit: c.interdit,
                })
                .await
        }
    }
}

#[component]
pub fn PageReglesSortie() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let regles = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let niveaux = session::client().regles_sortie_niveau().await?;
            let regimes = session::client().regles_sortie_regime().await?;
            // La liste des niveaux de l'établissement complète les sept habituels ; son absence ne bloque rien.
            let connus = session::client()
                .niveaux()
                .await
                .unwrap_or_default()
                .into_iter()
                .filter(|n| n.actif)
                .map(|n| n.libelle_court.unwrap_or(n.code))
                .collect::<Vec<_>>();
            Ok::<_, ApiError>((niveaux, regimes, connus))
        }
    });
    view! {
        <Title text="Règles de sortie"/>
        <EnTetePage titre="Règles de sortie".to_string()
            sous_titre="Ce que les familles peuvent autoriser, par niveau et par régime. La règle la plus stricte l'emporte.".to_string()>
            <LienBouton href="/web/parametres/etablissement" variante=Variante::Secondaire>"Autres réglages de sortie"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <ChangementSite/>
        {move || match regles.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des règles…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé à la vie scolaire et à la direction."/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/>
            }.into_any(),
            Some(Ok((niveaux, regimes, connus))) => view! {
                <section class="pile" aria-labelledby="rs-niveaux">
                    <h2 id="rs-niveaux">"Par niveau"</h2>
                    {lignes_niveau(&connus, &niveaux).into_iter().map(|(n, c, reglee)| view! {
                        <Ligne id=format!("n-{n}") titre=n.clone() cible=Cible::Niveau(n) initial=c reglee=reglee ecriture=ecriture/>
                    }).collect_view()}
                </section>
                <section class="pile" aria-labelledby="rs-regimes">
                    <h2 id="rs-regimes">"Par régime"</h2>
                    {REGIMES.iter().map(|(code, libelle)| {
                        let r = regimes.iter().find(|r| r.regime.eq_ignore_ascii_case(code));
                        let c = r.map_or(LIBRE, |r| Creneaux {
                            matin: r.matin_autorise,
                            midi: r.midi_autorise,
                            soir: r.soir_autorise,
                            interdit: r.choix_parent_interdit,
                        });
                        view! {
                            <Ligne id=format!("r-{code}") titre=libelle.to_string() cible=Cible::Regime(code) initial=c reglee=r.is_some() ecriture=ecriture/>
                        }
                    }).collect_view()}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn Ligne(
    id: String,
    titre: String,
    cible: Cible,
    initial: Creneaux,
    reglee: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let matin = RwSignal::new(initial.matin);
    let midi = RwSignal::new(initial.midi);
    let soir = RwSignal::new(initial.soir);
    let interdit = RwSignal::new(initial.interdit);
    let cible = StoredValue::new(cible);
    let nom = titre.clone();
    let valider = Callback::new(move |_: ()| {
        let c = Creneaux {
            matin: matin.get_untracked(),
            midi: midi.get_untracked(),
            soir: soir.get_untracked(),
            interdit: interdit.get_untracked(),
        };
        let nom = nom.clone();
        ecriture.lancer(async move {
            enregistrer(cible.get_value(), c).await?;
            Ok(format!("Règle « {nom} » enregistrée."))
        });
    });
    let etat = if reglee { "" } else { " (aucune règle)" };
    view! {
        <fieldset class="pile carte">
            <legend>{format!("{titre}{etat}")}</legend>
            <Case id=format!("rs-{id}-matin") libelle="Matin" coche=matin desactive=interdit/>
            <Case id=format!("rs-{id}-midi") libelle="Midi" coche=midi desactive=interdit/>
            <Case id=format!("rs-{id}-soir") libelle="Soir" coche=soir desactive=interdit/>
            <Case id=format!("rs-{id}-interdit") libelle="Aucune sortie, les familles ne choisissent pas" coche=interdit/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=valider>"Enregistrer"</Bouton>
        </fieldset>
    }
}

/// Laisser sortir un élève dont le prochain cours est sur un autre site.
#[component]
fn ChangementSite() -> impl IntoView {
    let coche = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lu = LocalResource::new(|| async { session::client().changement_site_autorise().await });
    Effect::new(move |_| {
        if let Some(Ok(v)) = lu.get() {
            coche.set(v);
        }
    });
    let enregistrer = Callback::new(move |_| {
        let v = coche.get_untracked();
        ecriture.lancer(async move {
            session::client().regler_changement_site(v).await?;
            Ok("Réglage enregistré.".to_string())
        });
    });
    view! {
        <section class="pile" aria-labelledby="rs-site">
            <h2 id="rs-site">"Changement de site"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ent_web_ui::Case id="rs-site-oui" libelle="Autoriser la sortie quand le cours suivant est sur un autre site" coche=coche/>
            <ent_web_ui::Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</ent_web_ui::Bouton>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regle(niveau: &str, midi: bool) -> RegleSortieNiveau {
        RegleSortieNiveau {
            niveau: niveau.into(),
            matin_autorise: false,
            midi_autorise: midi,
            soir_autorise: true,
            choix_parent_interdit: false,
        }
    }

    #[test]
    fn niveaux_habituels_puis_ceux_de_l_etablissement_sans_doublon() {
        let l = lignes_niveau(
            &["6ème".into(), "2de".into(), "CM2".into()],
            &[regle("cm2", true)],
        );
        assert_eq!(l.len(), 8);
        assert_eq!(l[0], ("6e".into(), LIBRE, false));
        assert_eq!(l[7].0, "CM2");
        assert!(l[7].2 && !l[7].1.matin && l[7].1.midi);
    }
}
