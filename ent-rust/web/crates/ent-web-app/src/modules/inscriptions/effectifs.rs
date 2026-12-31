//! `/web/inscriptions/effectifs` : prévisions de la rentrée par niveau (socle 3, I12). Les taux
//! sont des hypothèses saisies ; l'instantané permet de comparer à la même date l'an prochain.

use ent_web_api::{ApiError, EffectifsDemande, EffectifsDto, LigneEffectifs};
use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton,
    Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use super::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

/// Année de la prochaine rentrée : de septembre à décembre comme de janvier à août, la suivante.
fn annee_a_venir(annee: i32, mois: u32) -> String {
    let debut = if mois >= 9 { annee + 1 } else { annee };
    format!("{debut}-{}", debut + 1)
}

/// Un taux vide vaut la valeur par défaut du serveur ; sinon un entier de 0 à 100.
fn taux(saisie: &str) -> Result<Option<i16>, ()> {
    match saisie.trim() {
        "" => Ok(None),
        s => s
            .parse::<i16>()
            .ok()
            .filter(|t| (0..=100).contains(t))
            .map(Some)
            .ok_or(()),
    }
}

fn avant(avant: Option<&[LigneEffectifs]>, code: &str) -> String {
    avant
        .and_then(|l| l.iter().find(|x| x.niveau_code == code))
        .map_or("—".into(), |x| x.prevision.to_string())
}

fn csv(d: &EffectifsDto) -> String {
    let mut s = String::from(
        "Niveau;Actuels;Attendus;Dont confirmés;Départs;Admis à confirmer;Admis confirmés;Attente;Capacité;Prévision\n",
    );
    for l in &d.lignes {
        let libelle = l.libelle.replace(['"', ';', '\n'], " ");
        let libelle = libelle.trim_start_matches(['=', '+', '-', '@']);
        s.push_str(&format!(
            "{libelle};{};{};{};{};{};{};{};{};{}\n",
            l.actuels,
            l.attendus,
            l.dont_confirmes,
            l.departs,
            l.admis_a_confirmer,
            l.admis_confirmes,
            l.attente,
            l.capacite.map_or(String::new(), |c| c.to_string()),
            l.prevision
        ));
    }
    s
}

#[component]
pub fn PageEffectifsPrevisionnels() -> impl IntoView {
    let (a, m) = {
        use chrono::Datelike;
        let j = aujourdhui();
        (j.year(), j.month())
    };
    let annee = RwSignal::new(annee_a_venir(a, m));
    let reinsc = RwSignal::new(String::new());
    let desist = RwSignal::new(String::new());
    let demande = RwSignal::new(EffectifsDemande {
        annee_cible: annee.get_untracked(),
        taux_reinscription: None,
        taux_desistement: None,
    });
    let erreur = RwSignal::new(None::<String>);
    let donnees = LocalResource::new(move || {
        let d = demande.get();
        async move { session::client().effectifs_previsionnels(&d).await }
    });
    let calculer = Callback::new(move |_| {
        match (taux(&reinsc.get_untracked()), taux(&desist.get_untracked())) {
            (Ok(r), Ok(x)) => {
                erreur.set(None);
                demande.set(EffectifsDemande {
                    annee_cible: annee.get_untracked().trim().to_string(),
                    taux_reinscription: r,
                    taux_desistement: x,
                });
            }
            _ => erreur.set(Some("Un taux est un nombre de 0 à 100.".into())),
        }
    });
    let notifications = use_notifications();
    let instantane = Callback::new(move |_| {
        let d = demande.get_untracked();
        spawn_local(async move {
            match session::client().prendre_instantane_effectifs(&d).await {
                Ok(_) => {
                    notifications.succes("Instantané du jour enregistré.");
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    view! {
        <Title text="Prévisions d'effectifs"/>
        <EnTetePage titre="Prévisions d'effectifs" sous_titre="Montée, réinscriptions, départs et admissions par niveau".to_string()>
            <LienBouton href="/web/inscriptions" variante=Variante::Secondaire>"Campagnes et dossiers"</LienBouton>
        </EnTetePage>
        <ChampTexte id="eff-annee" libelle="Année scolaire visée (ex. 2027-2028)" valeur=annee/>
        <ChampTexte id="eff-reinsc" libelle="Réinscriptions attendues parmi les non confirmés (%, 100 si vide)" valeur=reinsc inputmode="numeric"/>
        <ChampTexte id="eff-desist" libelle="Désistements attendus parmi les admis (%, 0 si vide)" valeur=desist inputmode="numeric"/>
        <p><Bouton on_click=calculer>"Calculer"</Bouton></p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Calcul…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <AccesRefuse message="Les prévisions sont réservées à la direction et au secrétariat."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(d)) if d.lignes.is_empty() => view! {
                <EtatVide titre="Aucun niveau actif dans le référentiel."/>
            }.into_any(),
            Some(Ok(d)) => {
                let n1 = d.annee_precedente.as_ref().map(|i| i.lignes.clone());
                let pris = d.annee_precedente.as_ref().map(|i| format!("Comparaison avec l'instantané du {}.", date_heure_paris(i.pris_le)));
                let total: i64 = d.lignes.iter().map(|l| l.prevision).sum();
                let export = StoredValue::new(d.clone());
                view! {
                    <p>{format!("Total prévu : {total} élèves.")}</p>
                    {pris.map(|p| view! { <p class="texte-attenue">{p}</p> })}
                    <div class="classe-section">
                        <table class="tableau"><caption class="ui-sr">"Prévisions par niveau"</caption>
                            <thead><tr>
                                <th scope="col">"Niveau"</th><th scope="col">"Actuels"</th><th scope="col">"Attendus"</th><th scope="col">"Confirmés"</th><th scope="col">"Départs"</th>
                                <th scope="col">"Admis à confirmer"</th><th scope="col">"Admis confirmés"</th><th scope="col">"Attente"</th><th scope="col">"Places"</th>
                                <th scope="col">"Prévision"</th><th scope="col">"Même date, an passé"</th>
                            </tr></thead>
                            <tbody>
                                {d.lignes.iter().map(|l| {
                                    let plein = l.capacite.is_some_and(|c| l.prevision > c);
                                    view! {
                                        <tr>
                                            <th scope="row">{l.libelle.clone()}</th>
                                            <td>{l.actuels}</td><td>{l.attendus}</td><td>{l.dont_confirmes}</td><td>{l.departs}</td>
                                            <td>{l.admis_a_confirmer}</td><td>{l.admis_confirmes}</td><td>{l.attente}</td>
                                            <td>{l.capacite.map_or("—".to_string(), |c| c.to_string())}</td>
                                            <td><strong>{l.prevision}</strong>{plein.then_some(" (au-delà des places)")}</td>
                                            <td>{avant(n1.as_deref(), &l.niveau_code)}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                    <p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            let r = export.with_value(|d| enregistrer_telechargement(
                                &format!("previsions-{}.csv", d.annee_cible), "text/csv;charset=utf-8", format!("\u{feff}{}", csv(d)).as_bytes()));
                            if let Err(m) = r { erreur.set(Some(m)); }
                        })>"Exporter (tableur)"</Bouton>
                        " "
                        <Bouton variante=Variante::Secondaire on_click=instantane>"Enregistrer l'instantané du jour"</Bouton>
                    </p>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annee_taux_et_export() {
        assert_eq!(annee_a_venir(2026, 12), "2027-2028");
        assert_eq!(annee_a_venir(2027, 3), "2027-2028");
        assert_eq!(taux(" "), Ok(None));
        assert_eq!(taux("95"), Ok(Some(95)));
        assert!(taux("120").is_err());
        let d = EffectifsDto {
            annee_cible: "2027-2028".into(),
            taux_reinscription: 100,
            taux_desistement: 0,
            lignes: vec![LigneEffectifs {
                libelle: "=6e;A".into(),
                prevision: 3,
                ..Default::default()
            }],
            annee_precedente: None,
        };
        assert!(csv(&d).lines().nth(1).unwrap().starts_with("6e A;"));
    }
}
