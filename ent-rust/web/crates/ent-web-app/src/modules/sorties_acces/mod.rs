//! **Accès après la sortie** d'un élève (socle 27, palier G12) : délais de l'établissement, élèves partis, dates choisies
//! à la main pour un cas particulier. Les droits sont vérifiés par le serveur, qui dit ce que la personne peut modifier.

use chrono::NaiveDate;
use ent_web_api::sortie_acces_types::{ChoisirDatesSortieReq, ReglageSortieDto, SortieAccesDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Recherche,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Délai saisi : un nombre entier de mois, de 0 à 24.
fn mois(saisie: &str) -> Option<i16> {
    saisie.trim().parse().ok().filter(|m| (0..=24).contains(m))
}

fn jour(saisie: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d").ok()
}

fn phrase(ferme: bool, le: Option<NaiveDate>) -> String {
    match (ferme, le) {
        (true, Some(d)) => format!("fermé depuis le {}", d.format("%d/%m/%Y")),
        (true, None) => "fermé".to_string(),
        (false, Some(d)) => format!("ouvert jusqu'au {}", d.format("%d/%m/%Y")),
        (false, None) => "ouvert, sans date de fermeture".to_string(),
    }
}

/// Dates à envoyer : celle de l'élève est obligatoire ; celle de la famille peut rester vide (pas de fermeture).
fn requete(eleve: &str, famille: &str, motif: &str) -> Result<ChoisirDatesSortieReq, &'static str> {
    let compte_ferme_le =
        jour(eleve).ok_or("Indiquez la date de fermeture du compte de l'élève.")?;
    let famille_ferme_le = if famille.trim().is_empty() {
        None
    } else {
        Some(jour(famille).ok_or("La date choisie pour la famille n'est pas valable.")?)
    };
    if motif.trim().chars().count() < 3 {
        return Err("Indiquez le motif de ce choix.");
    }
    Ok(ChoisirDatesSortieReq {
        compte_ferme_le,
        famille_ferme_le,
        motif: motif.trim().to_string(),
    })
}

#[component]
pub fn PageSortiesAcces() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sorties_acces().await }
    });
    let recherche = RwSignal::new(String::new());
    let choisi = RwSignal::new(None::<SortieAccesDto>);
    let ouvert = RwSignal::new(false);
    view! {
        <Title text="Accès après la sortie"/>
        <EnTetePage
            surtitre="Conformité".to_string()
            titre="Accès après la sortie".to_string()
            sous_titre="Quand un élève quitte l'établissement, ses accès se ferment après un délai que vous choisissez.".to_string()
        >
            <LienBouton href="/web/rgpd/demandes" variante=Variante::Secondaire>"Demandes de droits"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <Dialogue ouvert=ouvert id="sortie-dates" titre="Choisir les dates de fermeture">
            {move || choisi.get().map(|s| view! { <Dates s=s ouvert=ouvert ecriture=ecriture/> })}
        </Dialogue>
        {move || match vue.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des sorties…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/>
            }.into_any(),
            Some(Ok(v)) => {
                let peut_modifier = v.peut_modifier;
                let sorties = StoredValue::new(v.sorties);
                view! {
                    {v.reglage.map(|r| view! { <Reglage r=r modifiable=v.peut_regler ecriture=ecriture/> })}
                    <section class="classe-section" aria-labelledby="sorties-titre">
                        <h2 id="sorties-titre">"Élèves partis"</h2>
                        {if sorties.with_value(Vec::is_empty) {
                            view! {
                                <EtatVide titre="Aucun élève parti ces deux dernières années"/>
                            }.into_any()
                        } else {
                            view! {
                                <Recherche id="sorties-recherche" libelle="Chercher un élève" valeur=recherche/>
                                <ul class="ui-liste">
                                    {move || {
                                        let q = recherche.get().trim().to_lowercase();
                                        sorties.with_value(|l| l.iter()
                                            .filter(|s| q.is_empty() || s.eleve.to_lowercase().contains(&q))
                                            .cloned()
                                            .map(|s| view! {
                                                <Ligne s=s modifiable=peut_modifier
                                                    on_choisir=Callback::new(move |s| {
                                                        choisi.set(Some(s));
                                                        ouvert.set(true);
                                                    })/>
                                            })
                                            .collect_view())
                                    }}
                                </ul>
                            }.into_any()
                        }}
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Reglage(r: ReglageSortieDto, modifiable: bool, ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(r.compte_eleve_mois.to_string());
    let famille = RwSignal::new(r.acces_famille_mois.to_string());
    let prevenir = RwSignal::new(r.prevenir_famille);
    let lu = move || Some((mois(&eleve.get())?, mois(&famille.get())?));
    let enregistrer = move || {
        let Some((compte_eleve_mois, acces_famille_mois)) = lu() else {
            return;
        };
        let corps = ReglageSortieDto {
            compte_eleve_mois,
            acces_famille_mois,
            prevenir_famille: prevenir.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().sorties_acces_regler(&corps).await?;
            Ok("Délais enregistrés : ils valent pour les prochaines sorties.".to_string())
        });
    };
    let fige = Signal::derive(move || !modifiable || ecriture.en_cours.get());
    view! {
        <section class="classe-section" aria-labelledby="sorties-reglage-titre">
            <h2 id="sorties-reglage-titre">"Délais de l'établissement"</h2>
            <p>"La famille garde toujours ses factures et la messagerie déjà reçue. Les avis quotidiens s'arrêtent dès la sortie."</p>
            <div class="rgpd-carte">
                <ChampTexte id="sorties-mois-eleve" libelle="Compte de l'élève : mois après la sortie" valeur=eleve
                    genre="number" inputmode="numeric" aide="0 ferme le compte le jour de la sortie." desactive=fige/>
                <ChampTexte id="sorties-mois-famille" libelle="Accès de la famille au dossier : mois après la sortie"
                    valeur=famille genre="number" inputmode="numeric" aide="De 0 à 24 mois." desactive=fige/>
                <Case id="sorties-prevenir" libelle="Prévenir la famille avant la fermeture" coche=prevenir desactive=fige/>
                {modifiable.then(|| view! {
                    <div class="rgpd-carte__actions">
                        <Bouton variante=Variante::Primaire
                            desactive=Signal::derive(move || ecriture.en_cours.get() || lu().is_none())
                            on_click=Callback::new(move |_| enregistrer())>
                            "Enregistrer les délais"
                        </Bouton>
                    </div>
                })}
            </div>
        </section>
    }
}

#[component]
fn Ligne(
    s: SortieAccesDto,
    modifiable: bool,
    on_choisir: Callback<SortieAccesDto>,
) -> impl IntoView {
    let detail = format!(
        "Sortie le {} · compte de l'élève {} · accès de la famille {}",
        s.sortie_le.format("%d/%m/%Y"),
        phrase(s.compte_ferme, Some(s.compte_ferme_le)),
        phrase(s.famille_fermee, s.famille_ferme_le),
    );
    let nom = s.eleve.clone();
    let choix = StoredValue::new(s.clone());
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom.clone()}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            {s.famille_prevenue.then(|| view! { <Badge libelle="Famille prévenue" ton=TonEtat::Info/> })}
            {s.dates_manuelles.then(|| view! { <Badge libelle="Dates choisies à la main"/> })}
            {modifiable.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| on_choisir.run(choix.get_value()))>
                    "Changer les dates"<span class="ui-sr">{format!(" de {nom}")}</span>
                </Bouton>
            })}
        </li>
    }
}

#[component]
fn Dates(s: SortieAccesDto, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let id = s.eleve_id;
    let eleve = RwSignal::new(s.compte_ferme_le.format("%Y-%m-%d").to_string());
    let famille = RwSignal::new(
        s.famille_ferme_le
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let motif = RwSignal::new(String::new());
    let refus = RwSignal::new(None::<String>);
    let enregistrer = move || match requete(
        &eleve.get_untracked(),
        &famille.get_untracked(),
        &motif.get_untracked(),
    ) {
        Err(m) => refus.set(Some(m.to_string())),
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client().sorties_acces_dates(id, &corps).await?;
                Ok("Dates enregistrées.".to_string())
            });
        }
    };
    view! {
        <p>{format!("{} : une date passée ferme l'accès, une date à venir le prolonge ou le rouvre.", s.eleve)}</p>
        <ChampTexte id="sortie-date-eleve" libelle="Fermeture du compte de l'élève" valeur=eleve genre="date" requis=true/>
        <ChampTexte id="sortie-date-famille" libelle="Fermeture de l'accès de la famille" valeur=famille genre="date"
            aide="Laissez vide pour ne pas le fermer."/>
        <ChampTexte id="sortie-date-motif" libelle="Motif" valeur=motif requis=true erreur=refus/>
        <div class="ui-dialogue__actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| enregistrer())>"Enregistrer"</Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delais_et_dates_saisis() {
        assert_eq!(mois(" 3 "), Some(3));
        assert_eq!(mois("0"), Some(0));
        assert_eq!(mois("25"), None);
        assert_eq!(mois("trois"), None);
        let r = requete("2027-07-10", "", " déménagement ").unwrap();
        assert_eq!(
            (r.famille_ferme_le, r.motif.as_str()),
            (None, "déménagement")
        );
        assert!(requete("", "", "motif").is_err());
        assert!(requete("2027-07-10", "demain", "motif").is_err());
        assert!(requete("2027-07-10", "2027-09-10", " ").is_err());
    }

    #[test]
    fn une_fermeture_a_venir_ne_se_dit_pas_faite() {
        let d = NaiveDate::from_ymd_opt(2027, 9, 1);
        assert_eq!(phrase(false, d), "ouvert jusqu'au 01/09/2027");
        assert_eq!(phrase(true, d), "fermé depuis le 01/09/2027");
        assert_eq!(phrase(false, None), "ouvert, sans date de fermeture");
    }
}
