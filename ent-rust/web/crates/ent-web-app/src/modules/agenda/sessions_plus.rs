//! Séances à places : outils de l'organisateur (lien public, répartition par vœux, export) et dépôt des vœux
//! par les familles. Aucune règle ici : le serveur décide.

use ent_types::agenda_sessions::*;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Selection, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{a_paris, date_longue};

/// Vœux classés proposés au plus à l'écran.
const RANGS: usize = 5;

fn adresse_complete(chemin: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        format!(
            "{}{chemin}",
            window().location().origin().unwrap_or_default()
        )
    }
    #[cfg(not(target_arch = "wasm32"))]
    chemin.to_string()
}

fn libelle_creneau(c: &CreneauSession) -> String {
    format!(
        "{} · {}–{}",
        date_longue(c.jour),
        c.heure_debut.format("%H:%M"),
        c.heure_fin.format("%H:%M")
    )
}

/// Avertissement au personnel : les versions de chaque responsable, datées, la plus récente d'abord.
fn desaccords(liste: &[DesaccordVoeux], creneaux: &[CreneauSession]) -> impl IntoView {
    let choix = |ids: &[Uuid]| {
        ids.iter()
            .enumerate()
            .filter_map(|(i, id)| {
                creneaux
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| format!("{}. {}", i + 1, libelle_creneau(c)))
            })
            .collect::<Vec<_>>()
            .join(" ; ")
    };
    let eleves = liste
        .iter()
        .map(|d| {
            let versions = d
                .versions
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let quand = a_paris(v.depose_le);
                    let retenue = if i == 0 { " (compte)" } else { "" };
                    let texte = format!(
                        "{}, le {} à {}{retenue} : {}",
                        v.auteur,
                        date_longue(quand.date()),
                        quand.format("%H:%M"),
                        choix(&v.creneaux)
                    );
                    view! { <li>{texte}</li> }
                })
                .collect_view();
            view! { <p>{d.eleve.clone()}</p><ul class="jvs-liste">{versions}</ul> }
        })
        .collect_view();
    view! {
        <div role="alert" class="pile">
            <h3>"Désaccord entre responsables"</h3>
            {eleves}
        </div>
    }
}

/// Bloc réservé à l'organisateur, hors du détail relu : l'adresse et l'aperçu ne s'effacent pas.
#[component]
pub fn OutilsOrganisateur(
    id: Uuid,
    detail: LocalResource<Result<SessionDetail, ApiError>>,
) -> impl IntoView {
    let lien =
        LocalResource::new(move || async move { session::client().session_lien_etat(id).await });
    let adresse = RwSignal::new(None::<String>);
    let jours = RwSignal::new("30".to_string());
    let apercu = RwSignal::new(None::<ApercuRepartition>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        lien.refetch();
        detail.refetch();
    }));
    let regler = move |par_voeux: bool| {
        ecriture.lancer(async move {
            session::client()
                .session_voeux_regler(id, &ReglageVoeux { par_voeux })
                .await?;
            Ok("Mode d'inscription enregistré.".to_string())
        });
    };
    let repartir = move |confirmer: bool, empreinte: Option<String>| {
        ecriture.lancer_unique("Vérifiez la séance avant de recommencer.", async move {
            let d = DemandeRepartition {
                confirmer,
                empreinte,
            };
            let a = session::client().session_repartir(id, &d).await?;
            if a.envoye {
                apercu.set(None);
                Ok("Places réparties, les familles sont prévenues.".to_string())
            } else {
                apercu.set(Some(a));
                Ok("Aperçu calculé : rien n'est encore enregistré.".to_string())
            }
        });
    };
    let exporter = move |_: ()| {
        ecriture.lancer(async move {
            let octets = session::client().session_inscrits_csv(id).await?;
            enregistrer_telechargement("inscrits.csv", "text/csv", &octets)
                .map_err(ApiError::Invalide)?;
            Ok("Liste exportée.".to_string())
        });
    };
    view! {
        <section class="pile" aria-label="Outils de l'organisateur">
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(exporter)>
                "Exporter les inscrits (CSV)"
            </Bouton>
            {move || detail.get().and_then(Result::ok).map(|d| {
                let brouillon = d.statut == "brouillon";
                let par_voeux = d.voeux.par_voeux;
                view! {
                    {brouillon.then(|| view! {
                        <Bouton
                            variante=Variante::Secondaire
                            taille=Taille::Compacte
                            on_click=Callback::new(move |_| regler(!par_voeux))
                        >
                            {if par_voeux { "Revenir à l'inscription directe" } else { "Répartir par vœux des familles" }}
                        </Bouton>
                    })}
                    {(par_voeux && !d.voeux.repartie).then(|| view! {
                        <p>{format!("Répartition par vœux : {} élève(s) ont classé des créneaux.", d.voeux.nb_eleves)}</p>
                        {if d.statut == "close" {
                            view! {
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| repartir(false, None))>
                                    "Préparer la répartition"
                                </Bouton>
                            }.into_any()
                        } else {
                            view! { <p class="texte-attenue">"Fermez les inscriptions pour répartir les places."</p> }.into_any()
                        }}
                    })}
                    {d.voeux.repartie.then(|| view! { <p>"Les places ont été réparties."</p> })}
                    {(!d.voeux.desaccords.is_empty()).then(|| desaccords(&d.voeux.desaccords, &d.creneaux))}
                }
            })}
            {move || apercu.get().map(|a| {
                let empreinte = a.empreinte.clone();
                view! {
                    <div role="alertdialog" aria-label="Confirmer la répartition">
                        <p>{format!(
                            "{} élève(s) placé(s), dont {} sur leur premier choix ; {} sans place. Un message partira à {} destinataire(s).",
                            a.nb_places, a.nb_premier_choix, a.nb_sans_place, a.nb_destinataires,
                        )}</p>
                        {(a.nb_divergents > 0).then(|| view! {
                            <p>{format!(
                                "{} élève(s) : deux responsables ont classé différemment, les vœux les plus récents comptent.",
                                a.nb_divergents,
                            )}</p>
                        })}
                        <Bouton
                            variante=Variante::Primaire
                            en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| repartir(true, Some(empreinte.clone())))
                        >
                            "Confirmer la répartition"
                        </Bouton>
                        <Bouton variante=Variante::Discret on_click=Callback::new(move |_| apercu.set(None))>
                            "Retour"
                        </Bouton>
                    </div>
                }
            })}
            <h3>"Lien public"</h3>
            <p class="texte-attenue">
                "La page montre le titre, la description, les créneaux et les places restantes à toute personne qui a l'adresse : n'écrivez aucun nom dans le titre ni la description."
            </p>
            {move || lien.get().and_then(Result::ok).map(|etat| match etat.expire_le {
                None => view! { <p>"Aucun lien actif."</p> }.into_any(),
                Some(e) => view! {
                    <p>{format!("Lien actif jusqu'au {}.", date_longue(a_paris(e).date()))}</p>
                    <Bouton
                        variante=Variante::Discret
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().session_lien_revoquer(id).await?;
                                adresse.set(None);
                                Ok("Lien révoqué.".to_string())
                            });
                        })
                    >
                        "Révoquer le lien"
                    </Bouton>
                }.into_any(),
            })}
            <Selection
                id="ses-lien-jours"
                libelle="Durée du lien"
                valeur=jours
                options=["7", "30", "90", "180"].iter().map(|j| (j.to_string(), format!("{j} jours"))).collect()
            />
            <Bouton
                variante=Variante::Secondaire
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    let a = ActivationLien { jours: jours.get_untracked().parse().unwrap_or(30) };
                    ecriture.lancer(async move {
                        let c = session::client().session_lien_activer(id, &a).await?;
                        adresse.set(Some(adresse_complete(&c.chemin)));
                        Ok("Lien créé : copiez-le maintenant, il ne sera plus affiché.".to_string())
                    });
                })
            >
                "Créer un nouveau lien public"
            </Bouton>
            {move || adresse.get().map(|a| view! { <p><code>{a}</code></p> })}
        </section>
    }
}

/// Après la répartition : élèves pour qui mes vœux n'ont rien donné. Un autre responsable a pu obtenir une place ;
/// elle ne se lit pas ici.
pub fn voeux_non_retenus(d: &SessionDetail) -> Vec<String> {
    d.voeux
        .mes_voeux
        .iter()
        .filter(|v| !d.inscriptions.iter().any(|i| i.eleve_id == v.eleve_id))
        .filter_map(|v| d.eleves.iter().find(|e| e.eleve_id == v.eleve_id))
        .map(|e| {
            format!(
                "Les places sont réparties : vos vœux pour {} n'ont pas été retenus.",
                e.nom
            )
        })
        .collect()
}

/// Dépôt des vœux d'une famille ou d'un élève.
#[component]
pub fn VoeuxFamille(detail: SessionDetail, ecriture: Ecriture) -> impl IntoView {
    let id = detail.id;
    let eleve = RwSignal::new(String::new());
    let choix: [RwSignal<String>; RANGS] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let accompagnants = RwSignal::new("0".to_string());
    let erreur = RwSignal::new(None::<String>);
    let mut eleves = vec![(String::new(), "— Choisir l'élève —".to_string())];
    eleves.extend(
        detail
            .eleves
            .iter()
            .map(|e| (e.eleve_id.to_string(), e.nom.clone())),
    );
    let mut creneaux = vec![(String::new(), "—".to_string())];
    creneaux.extend(
        detail
            .creneaux
            .iter()
            .filter(|c| !c.annule && !c.passe)
            .map(|c| (c.id.to_string(), libelle_creneau(c))),
    );
    let rangs = RANGS.min(creneaux.len() - 1);
    let enregistres: Vec<String> = detail
        .voeux
        .mes_voeux
        .iter()
        .map(|v| {
            let nom = detail
                .eleves
                .iter()
                .find(|e| e.eleve_id == v.eleve_id)
                .map(|e| e.nom.clone())
                .unwrap_or_default();
            let liste: Vec<String> = v
                .creneaux
                .iter()
                .enumerate()
                .filter_map(|(i, id)| {
                    let c = detail.creneaux.iter().find(|c| c.id == *id)?;
                    Some(format!("{}. {}", i + 1, libelle_creneau(c)))
                })
                .collect();
            format!("{nom} : {}", liste.join(" ; "))
        })
        .collect();
    let deposer = move |retirer: bool| {
        let Ok(eleve_id) = Uuid::parse_str(&eleve.get_untracked()) else {
            erreur.set(Some("Choisissez d'abord l'élève.".into()));
            return;
        };
        let voulus: Vec<Uuid> = if retirer {
            vec![]
        } else {
            choix
                .iter()
                .filter_map(|c| Uuid::parse_str(&c.get_untracked()).ok())
                .collect()
        };
        if !retirer && voulus.is_empty() {
            erreur.set(Some("Classez au moins un créneau.".into()));
            return;
        }
        erreur.set(None);
        let v = SaisieVoeux {
            eleve_id,
            creneaux: voulus,
            accompagnants: accompagnants.get_untracked().trim().parse().unwrap_or(0),
        };
        ecriture.lancer(async move {
            session::client().session_voeux_deposer(id, &v).await?;
            Ok("Vœux enregistrés. La place sera connue après la répartition.".to_string())
        });
    };
    view! {
        <section class="pile" aria-label="Mes vœux">
            <p>"Classez les créneaux : les places seront réparties après la clôture. Si un autre responsable dépose aussi des vœux, les plus récents comptent."</p>
            {enregistres.into_iter().map(|l| view! { <p>{l}</p> }).collect_view()}
            {detail.voeux.je_peux_deposer.then(|| view! {
                <Selection id="ses-voeu-eleve" libelle="Pour quel élève" valeur=eleve options=eleves.clone()/>
                {choix
                    .into_iter()
                    .take(rangs)
                    .enumerate()
                    .map(|(i, c)| view! {
                        <Selection
                            id=format!("ses-voeu-{i}")
                            libelle=format!("Choix n° {}", i + 1)
                            valeur=c
                            options=creneaux.clone()
                        />
                    })
                    .collect_view()}
                {(detail.accompagnants_max > 0).then(|| view! {
                    <Selection
                        id="ses-voeu-acc"
                        libelle="Accompagnants"
                        valeur=accompagnants
                        options=(0..=detail.accompagnants_max).map(|n| (n.to_string(), n.to_string())).collect()
                    />
                })}
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| deposer(false))>
                    "Enregistrer mes vœux"
                </Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| deposer(true))>
                    "Retirer mes vœux"
                </Bouton>
            })}
        </section>
    }
}
