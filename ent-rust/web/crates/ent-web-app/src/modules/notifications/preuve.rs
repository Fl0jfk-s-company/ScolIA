//! Suivi des envois, ligne par ligne (socle 8, N13) : adresse ou numéro en entier avec un motif, dossier de preuve d'un avis,
//! d'un élève ou d'une personne, et gel d'un avis contre la purge. Les droits et la trace des accès sont au serveur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_web_api::{DossierPreuve, LigneEnvoi, PorteeDossier};
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Squelette, Taille, Variante};
use leptos::prelude::*;

use super::modele::{libelle_canal, libelle_statut_remise};
use crate::modules::frm::resultats::adresse_donnees_csv;
use crate::modules::rh_statut::modele::{cellule_csv, csv};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};

/// Date facultative saisie dans un champ : vide = pas de borne.
fn date_saisie(v: &str) -> Result<Option<NaiveDate>, ()> {
    match v.trim() {
        "" => Ok(None),
        d => d.parse().map(Some).map_err(|_| ()),
    }
}

/// Étapes connues d'un envoi, dans l'ordre : « transmis » n'est pas « remis », ni « lu ».
fn etapes(l: &LigneEnvoi) -> [(&'static str, Option<DateTime<Utc>>); 6] {
    [
        ("Prévu", l.planifiee_pour),
        ("Transmis", l.transmise_le),
        ("Remis", l.remise_le),
        ("Ouvert", l.ouvert_le),
        ("Lu", l.lu_le),
        ("Pris connaissance", l.accuse_le),
    ]
}

/// Le dossier en tableur, avec la date d'établissement et l'empreinte en tête.
fn dossier_csv(d: &DossierPreuve) -> String {
    let mut entete = vec!["Créé", "Avis", "Élève", "Destinataire", "Canal", "Adresse"];
    entete.extend(["État", "Motif", "Prévu", "Transmis", "Remis", "Ouvert"]);
    entete.extend(["Lu", "Pris connaissance"]);
    let lignes: Vec<Vec<String>> = d
        .lignes
        .iter()
        .map(|l| {
            let mut c = vec![
                date_heure_paris(l.cree_le),
                l.libelle.clone(),
                l.eleve.clone().unwrap_or_default(),
                l.destinataire.clone(),
                l.canal
                    .as_deref()
                    .map(libelle_canal)
                    .unwrap_or("Aucun")
                    .to_string(),
                l.destination.clone().unwrap_or_default(),
                libelle_statut_remise(&l.statut).to_string(),
                l.exclusion
                    .clone()
                    .or_else(|| l.motif.clone())
                    .unwrap_or_default()
                    .replace('_', " "),
            ];
            c.extend(
                etapes(l)
                    .iter()
                    .map(|(_, d)| d.map(date_heure_paris).unwrap_or_default()),
            );
            c.iter().map(|v| cellule_csv(v)).collect()
        })
        .collect();
    let mut s = csv(&entete, &lignes);
    s.push_str(&format!(
        "Établi le;{}\nEmpreinte du dossier;{}\n",
        date_heure_paris(d.etabli_le),
        d.empreinte
    ));
    s
}

/// Ce qu'on peut faire d'une ligne du journal.
#[component]
pub fn DetailEnvoi(
    choisi: RwSignal<Option<LigneEnvoi>>,
    portee: RwSignal<Option<PorteeDossier>>,
    gels_a_relire: RwSignal<u32>,
) -> impl IntoView {
    view! {
        {move || choisi.get().map(|l| view! {
            <UnEnvoi ligne=l choisi=choisi portee=portee gels_a_relire=gels_a_relire/>
        })}
    }
}

#[component]
fn UnEnvoi(
    ligne: LigneEnvoi,
    choisi: RwSignal<Option<LigneEnvoi>>,
    portee: RwSignal<Option<PorteeDossier>>,
    gels_a_relire: RwSignal<u32>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| gels_a_relire.update(|n| *n += 1)));
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let dresser = move |base: PorteeDossier| match (
        date_saisie(&du.get_untracked()),
        date_saisie(&au.get_untracked()),
    ) {
        (Ok(du), Ok(au)) => portee.set(Some(PorteeDossier { du, au, ..base })),
        _ => ecriture.erreur.set(Some("Date non reconnue.".into())),
    };
    let titre = format!("{} : {}", ligne.libelle, ligne.destinataire);
    let avis_id = ligne.avis_id;
    let (eleve_id, personne_id) = (ligne.eleve_id, ligne.personne_id);
    let adresse = ligne
        .destination
        .is_some()
        .then_some(ligne.remise_id)
        .flatten();
    let suivi: Vec<String> = etapes(&ligne)
        .into_iter()
        .filter_map(|(n, d)| d.map(|d| format!("{n} : {}", date_heure_paris(d))))
        .collect();
    // Le détail s'ouvre sous les cent lignes du journal : on l'amène à l'écran.
    let racine = NodeRef::<leptos::html::Section>::new();
    Effect::new(move |_| {
        if let Some(section) = racine.get() {
            section.scroll_into_view();
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="envoi-detail" node_ref=racine>
            <h2 id="envoi-detail" class="vs-section-titre">{titre}</h2>
            <RetourEcriture ecriture=ecriture/>
            <ul>{suivi.into_iter().map(|s| view! { <li>{s}</li> }).collect_view()}</ul>

            {adresse.map(|remise| view! { <AdresseEntiere remise=remise ecriture=ecriture/> })}

            <h3>"Dossier de preuve"</h3>
            <div class="ra-actions">
                <ChampTexte id="preuve-du" libelle="Depuis le (facultatif)" valeur=du genre="date"/>
                <ChampTexte id="preuve-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            </div>
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dresser(PorteeDossier { avis_id: Some(avis_id), ..Default::default() }))>"De cet avis"</Bouton>
                {eleve_id.map(|e| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dresser(PorteeDossier { eleve_id: Some(e), ..Default::default() }))>"De cet élève"</Bouton>
                })}
                {personne_id.map(|p| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| dresser(PorteeDossier { personne_id: Some(p), ..Default::default() }))>"De cette personne (droit d'accès)"</Bouton>
                })}
            </div>

            {move || moteur.get().a("notifications.parametrer").then(|| view! { <Geler avis_id=avis_id ecriture=ecriture/> })}

            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| choisi.set(None))>"Fermer le détail"</Bouton>
        </section>
    }
}

#[component]
fn AdresseEntiere(remise: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let entiere = RwSignal::new(None::<String>);
    view! {
        <h3>"Adresse ou numéro en entier"</h3>
        {move || match entiere.get() {
            Some(a) => view! { <p><strong>{a}</strong></p> }.into_any(),
            None => view! {
                <div class="ra-actions">
                    <ChampTexte id="envoi-motif" libelle="Motif (il est inscrit au journal des accès)" valeur=motif/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move {
                            let a = session::client().demasquer_envoi(remise, &m).await?;
                            let _ = entiere.try_set(Some(a));
                            Ok("Consultation inscrite au journal des accès.".to_string())
                        });
                    })>"Afficher en entier"</Bouton>
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn Geler(avis_id: uuid::Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let jusqu_au = RwSignal::new(String::new());
    view! {
        <h3>"Conserver cet avis (litige, procédure)"</h3>
        <div class="ra-actions">
            <ChampTexte id="gel-motif" libelle="Motif" valeur=motif/>
            <ChampTexte id="gel-fin" libelle="Jusqu'au" valeur=jusqu_au genre="date"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(Some(fin)) = date_saisie(&jusqu_au.get_untracked()) else {
                    ecriture.erreur.set(Some("Indiquez jusqu'à quelle date conserver l'avis.".into()));
                    return;
                };
                let m = motif.get_untracked();
                ecriture.lancer(async move {
                    session::client().geler_envoi(avis_id, &m, fin).await?;
                    Ok("Cet avis ne sera pas effacé avant la date choisie.".to_string())
                });
            })>"Conserver"</Bouton>
        </div>
    }
}

/// Avis soustraits à la purge. Réservé à qui règle la conservation : la section se tait sinon.
#[component]
pub fn Gels(a_relire: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        {move || moteur.get().a("notifications.parametrer").then(|| view! { <ListeGels a_relire=a_relire/> })}
    }
}

#[component]
fn ListeGels(a_relire: RwSignal<u32>) -> impl IntoView {
    let gels = LocalResource::new(move || {
        a_relire.track();
        async { session::client().gels_envois().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| gels.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="envois-gels">
            <h2 id="envois-gels" class="vs-section-titre">"Avis conservés malgré la purge"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match gels.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| gels.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avis conservé à part."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|g| {
                            let id = g.id;
                            let nom = format!("{} du {}", g.libelle, date_heure_paris(g.avis_du));
                            let accessible = format!("Ne plus conserver : {nom}");
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{nom}</strong>
                                        <p class="texte-attenue">{format!("{}, jusqu'au {}", g.motif, date_complete(g.jusqu_au))}</p>
                                    </div>
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours libelle_accessible=accessible
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().lever_gel_envoi(id).await?;
                                            Ok("L'avis suit de nouveau la durée de conservation.".to_string())
                                        }))
                                    >"Ne plus conserver"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Le dossier demandé : la légende et l'empreinte l'accompagnent toujours.
#[component]
pub fn DossierDePreuve(portee: RwSignal<Option<PorteeDossier>>) -> impl IntoView {
    view! {
        {move || portee.get().map(|p| view! { <Dossier demande=p portee=portee/> })}
    }
}

#[component]
fn Dossier(demande: PorteeDossier, portee: RwSignal<Option<PorteeDossier>>) -> impl IntoView {
    // Chaque lecture est inscrite au journal des accès : une seule par demande.
    let dossier =
        LocalResource::new(move || async move { session::client().dossier_preuve(demande).await });
    view! {
        <section class="ra-section" aria-labelledby="envois-preuve">
            <h2 id="envois-preuve" class="vs-section-titre">"Dossier de preuve"</h2>
            {move || match dossier.get() {
                None => view! { <Squelette lignes=4 libelle="Établissement du dossier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Contenu dossier=d/> }.into_any(),
            }}
            <p class="sans-impression">
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| portee.set(None))>"Fermer le dossier"</Bouton>
            </p>
        </section>
    }
}

#[component]
fn Contenu(dossier: DossierPreuve) -> impl IntoView {
    let adresse = adresse_donnees_csv(dossier_csv(&dossier).trim_start_matches('\u{feff}'));
    let imprimer = Callback::new(|_| {
        #[cfg(target_arch = "wasm32")]
        if let Some(w) = web_sys::window() {
            let _ = w.print();
        }
    });
    view! {
        <p>{format!("Établi le {}. {} ligne(s).", date_heure_paris(dossier.etabli_le), dossier.lignes.len())}</p>
        <p class="texte-attenue">{format!("Empreinte du dossier : {}", dossier.empreinte)}</p>
        <div class="ra-actions sans-impression">
            <a href=adresse download="dossier-de-preuve.csv">"Télécharger (tableur)"</a>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=imprimer>"Imprimer"</Bouton>
        </div>
        <dl>
            {dossier.legende.iter().map(|(mot, sens)| view! {
                <dt>{mot.replace("accuse", "pris connaissance").replace("planifiee", "prévu")}</dt><dd>{sens.clone()}</dd>
            }).collect_view()}
        </dl>
        <table>
            <caption>"Envois du dossier"</caption>
            <thead><tr><th scope="col">"Avis"</th><th scope="col">"Destinataire"</th><th scope="col">"Canal"</th><th scope="col">"État"</th><th scope="col">"Étapes"</th></tr></thead>
            <tbody>
                {dossier.lignes.iter().map(|l| {
                    let suivi = etapes(l).into_iter()
                        .filter_map(|(n, d)| d.map(|d| format!("{n} {}", date_heure_paris(d))))
                        .collect::<Vec<_>>()
                        .join(", ");
                    view! {
                        <tr>
                            <td>{l.libelle.clone()} {l.eleve.as_ref().map(|e| format!(" ({e})"))}</td>
                            <td>{l.destinataire.clone()} {l.destination.as_ref().map(|d| format!(" ({d})"))}</td>
                            <td>{l.canal.as_deref().map(libelle_canal).unwrap_or("Aucun")}</td>
                            <td>{libelle_statut_remise(&l.statut)}</td>
                            <td>{suivi}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_vide_sans_borne_et_date_fausse_refusee() {
        assert_eq!(date_saisie(" "), Ok(None));
        assert_eq!(
            date_saisie("2026-12-28"),
            Ok(NaiveDate::from_ymd_opt(2026, 12, 28))
        );
        assert!(date_saisie("28/12").is_err());
    }

    #[test]
    fn portee_en_parametres() {
        let id = uuid::Uuid::nil();
        let p = PorteeDossier {
            eleve_id: Some(id),
            du: NaiveDate::from_ymd_opt(2026, 9, 1),
            ..Default::default()
        };
        assert_eq!(p.requete(), format!("eleve_id={id}&du=2026-09-01"));
    }

    #[test]
    fn dossier_en_tableur_sans_formule_et_avec_empreinte() {
        let d: DossierPreuve = serde_json::from_value(serde_json::json!({
            "lignes": [{
                "avis_id": uuid::Uuid::nil(), "cree_le": "2026-12-28T10:00:00Z", "libelle": "=1+1",
                "eleve": null, "eleve_id": null, "destinataire": "Parent; test", "personne_id": null,
                "remise_id": null, "canal": "sms", "statut": "transmise", "motif": null,
                "exclusion": null, "destination": "06 ** ** ** 00", "planifiee_pour": null,
                "transmise_le": "2026-12-28T10:01:00Z", "remise_le": null, "ouvert_le": null,
                "lu_le": null, "accuse_le": null
            }],
            "legende": [["transmise", "Confié au fournisseur."]],
            "etabli_le": "2026-12-28T11:00:00Z",
            "empreinte": "abc123"
        }))
        .unwrap();
        let s = dossier_csv(&d);
        assert!(s.contains(";'=1+1;"));
        assert!(s.contains(";Parent  test;"));
        assert!(s.ends_with("Empreinte du dossier;abc123\n"));
    }
}
