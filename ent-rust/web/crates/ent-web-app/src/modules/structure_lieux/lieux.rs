//! STR-109 — les lieux hors de l'établissement : gymnase municipal, piscine, salle prêtée. On note qui
//! le prête et le temps de trajet, que l'emploi du temps doit prévoir.

use ent_types::structure::{LieuDto, LieuSaisieDto};
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;

use super::{Commun, Fermeture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

const MODES: [(&str, &str); 4] = [
    ("pied", "À pied"),
    ("car", "En car"),
    ("transport_commun", "Transports en commun"),
    ("autre", "Autre"),
];

fn resume(l: &LieuDto) -> String {
    let mode = l
        .mode_trajet
        .as_deref()
        .and_then(|m| MODES.iter().find(|(c, _)| *c == m))
        .map(|(_, t)| t.to_lowercase());
    let trajet = match (l.trajet_minutes, mode) {
        (Some(min), Some(m)) => Some(format!("{min} min {m}")),
        (Some(min), None) => Some(format!("{min} min de trajet")),
        (None, m) => m,
    };
    [l.adresse.clone(), l.proprietaire.clone(), trajet]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// La saisie prête pour le serveur, ou ce qui manque.
fn preparer(
    code: &str,
    libelle: &str,
    adresse: &str,
    proprietaire: &str,
    minutes: &str,
    mode: &str,
    convention: Option<uuid::Uuid>,
) -> Result<LieuSaisieDto, String> {
    let texte = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
    let code = texte(code).ok_or("Indiquez le code du lieu.")?;
    let libelle = texte(libelle).ok_or("Indiquez le nom du lieu.")?;
    let trajet_minutes = match texte(minutes) {
        None => None,
        Some(m) => Some(
            m.parse::<i16>()
                .ok()
                .filter(|m| (0..=240).contains(m))
                .ok_or("Le trajet est un nombre de minutes entre 0 et 240.")?,
        ),
    };
    Ok(LieuSaisieDto {
        code,
        libelle,
        adresse: texte(adresse),
        proprietaire: texte(proprietaire),
        convention_document_id: convention,
        trajet_minutes,
        mode_trajet: texte(mode),
    })
}

#[component]
pub(super) fn SectionLieux(version: RwSignal<u32>, commun: Commun) -> impl IntoView {
    let lieux = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().structure_lieux_exterieurs().await }
    });
    view! {
        <section class="stl-section" aria-labelledby="stl-lieux">
            <h2 id="stl-lieux" class="vs-section-titre">"Lieux extérieurs"</h2>
            {move || match lieux.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des lieux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lieux.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun lieu extérieur" message="Déclarez le gymnase, la piscine ou la salle prêtée par la commune."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="stl-sites">
                        {l.into_iter().map(|x| view! { <Ligne lieu=x commun=commun/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Show when=move || commun.gerer.get()>
                <details class="stl-ajout">
                    <summary>"Ajouter un lieu"</summary>
                    <Formulaire lieu=None commun=commun/>
                </details>
            </Show>
        </section>
    }
}

#[component]
fn Ligne(lieu: LieuDto, commun: Commun) -> impl IntoView {
    let detail = resume(&lieu);
    let ferme = lieu.ferme_le;
    let (id, nom) = (lieu.id, lieu.libelle.clone());
    let titre = format!("{} — {}", lieu.code, lieu.libelle);
    let modifiable = StoredValue::new(lieu);
    let fermer = Callback::new(move |_| {
        commun.a_fermer.set(Some(Fermeture::Lieu(id, nom.clone())));
        commun.ouvert.set(true);
    });
    view! {
        <li>
            <p>
                <strong>{titre}</strong>
                {ferme.map(|d| view! { " " <Badge libelle=format!("Fermé le {}", date_longue(d)) ton=TonEtat::Neutre/> })}
            </p>
            {(!detail.is_empty()).then(|| view! { <p>{detail}</p> })}
            <Show when=move || commun.gerer.get() && ferme.is_none()>
                <details class="stl-ajout">
                    <summary>"Modifier"</summary>
                    <Formulaire lieu=Some(modifiable.get_value()) commun=commun/>
                </details>
                <Bouton variante=Variante::Secondaire on_click=fermer>"Fermer ce lieu"</Bouton>
            </Show>
        </li>
    }
}

#[component]
fn Formulaire(lieu: Option<LieuDto>, commun: Commun) -> impl IntoView {
    let id = lieu.as_ref().map(|l| l.id);
    let convention = lieu.as_ref().and_then(|l| l.convention_document_id);
    let prefixe = id.map_or_else(|| "nouveau".to_string(), |i| i.to_string());
    let l = lieu.unwrap_or_else(|| LieuDto {
        id: uuid::Uuid::nil(),
        code: String::new(),
        libelle: String::new(),
        adresse: None,
        proprietaire: None,
        convention_document_id: None,
        trajet_minutes: None,
        mode_trajet: None,
        ferme_le: None,
    });
    let code = RwSignal::new(l.code);
    let libelle = RwSignal::new(l.libelle);
    let adresse = RwSignal::new(l.adresse.unwrap_or_default());
    let proprietaire = RwSignal::new(l.proprietaire.unwrap_or_default());
    let minutes = RwSignal::new(l.trajet_minutes.map(|m| m.to_string()).unwrap_or_default());
    let mode = RwSignal::new(l.mode_trajet.unwrap_or_default());
    let enregistrer = Callback::new(move |_| {
        match preparer(
            &code.get_untracked(),
            &libelle.get_untracked(),
            &adresse.get_untracked(),
            &proprietaire.get_untracked(),
            &minutes.get_untracked(),
            &mode.get_untracked(),
            convention,
        ) {
            Err(m) => commun.ecriture.erreur.set(Some(m)),
            Ok(saisie) => commun.ecriture.lancer(async move {
                let l = session::client()
                    .structure_enregistrer_lieu(id, &saisie)
                    .await?;
                Ok(format!("Lieu « {} » enregistré.", l.libelle))
            }),
        }
    });
    let mut modes = vec![(String::new(), "Non précisé".to_string())];
    modes.extend(MODES.iter().map(|(c, t)| (c.to_string(), t.to_string())));
    view! {
        <div class="stl-champs">
            <ChampTexte id=format!("stl-lieu-code-{prefixe}") libelle="Code" valeur=code requis=true/>
            <ChampTexte id=format!("stl-lieu-libelle-{prefixe}") libelle="Nom" valeur=libelle requis=true/>
            <ChampTexte id=format!("stl-lieu-adresse-{prefixe}") libelle="Adresse" valeur=adresse/>
            <ChampTexte id=format!("stl-lieu-proprio-{prefixe}") libelle="Prêté ou loué par" valeur=proprietaire/>
            <ChampTexte id=format!("stl-lieu-trajet-{prefixe}") libelle="Trajet (minutes)" valeur=minutes inputmode="numeric"/>
            <Selection id=format!("stl-lieu-mode-{prefixe}") libelle="Moyen" valeur=mode options=modes/>
            <Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_trajet_est_borne_et_le_code_obligatoire() {
        assert!(preparer("", "Gymnase", "", "", "", "", None).is_err());
        assert!(preparer("GYM", "Gymnase", "", "", "241", "", None).is_err());
        let s = preparer(" GYM ", "Gymnase", " ", "Mairie", "10", "pied", None).expect("valide");
        assert_eq!(
            (s.code.as_str(), s.adresse, s.trajet_minutes),
            ("GYM", None, Some(10))
        );
    }
}
