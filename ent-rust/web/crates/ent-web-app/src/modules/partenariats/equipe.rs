//! `/web/partenariats` : offres, publication, dates, inscriptions et export. Droit : `periscolaire.gerer`.

use ent_web_api::types_partenariats::*;
use ent_web_api::{adresse_export_partenariat, ApiError};
use ent_web_ui::{
    use_notifications, AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection,
    Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::geste;
use super::modele::{libelle_paiement, libelle_statut_inscription, libelle_statut_offre, lignes};
use crate::modules::inscriptions::modele_decisions::lire_publication;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, date_heure_paris, paris_vers_utc};

#[component]
pub fn PageEquipePartenariats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().partenariats().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let choisie = RwSignal::new(None::<String>);
    view! {
        <Title text="Partenariats"/>
        <EnTetePage titre="Partenariats" sous_titre="Offres, inscriptions et suivi".to_string()/>
        <p>"Catalogue public : "<a href="/web/offres-partenaires">"/web/offres-partenaires"</a></p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des offres…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé à l'équipe qui gère le périscolaire."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) => {
                let mut choix: Vec<(String, String)> = l.iter().map(|o| (
                    o.id.to_string(),
                    format!("{} ({}, {} à valider)", o.fiche.titre, libelle_statut_offre(&o.statut), o.a_valider),
                )).collect();
                choix.push((String::new(), "Nouvelle offre".into()));
                let selection = RwSignal::new(
                    choisie.get_untracked().unwrap_or_else(|| choix[0].0.clone()),
                );
                Effect::new(move |_| choisie.set(Some(selection.get())));
                let vide = l.is_empty();
                let l = StoredValue::new(l);
                view! {
                    {vide.then(|| view! { <EtatVide titre="Aucune offre" message="Créez la première ci-dessous."/> })}
                    <Selection id="part-offre" libelle="Offre" valeur=selection options=choix/>
                    {move || {
                        let id = selection.get().parse::<Uuid>().ok();
                        match l.with_value(|l| l.iter().find(|o| Some(o.id) == id).cloned()) {
                            Some(o) => view! { <Suivi offre=o recharger=recharger/> }.into_any(),
                            None => view! { <Reglages offre=None niveaux=Vec::new() recharger=recharger/> }.into_any(),
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Reglages(
    offre: Option<PartOffreDto>,
    niveaux: Vec<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let id = offre.as_ref().map(|o| o.id);
    let f = offre.map(|o| o.fiche).unwrap_or_else(|| PartOffreBody {
        inscription_en_ligne: true,
        catalogue_public: true,
        ..Default::default()
    });
    let s = |v: &str| RwSignal::new(v.to_string());
    let moment = |t: Option<chrono::DateTime<chrono::Utc>>| {
        RwSignal::new(
            t.map(|t| a_paris(t).format("%Y-%m-%dT%H:%M").to_string())
                .unwrap_or_default(),
        )
    };
    let (titre, partenaire, resume, description) = (
        s(&f.titre),
        s(&f.partenaire),
        s(&f.resume),
        s(&f.description),
    );
    let (categorie, tarif, contact, engagement) = (
        s(&f.categorie),
        s(&f.tarif),
        s(&f.contact),
        s(&f.engagement),
    );
    let questions = s(&f.questions.join("\n"));
    let destinataires = s(&f.destinataires.join(", "));
    let places = s(&f.places_max.map(|p| p.to_string()).unwrap_or_default());
    let (ouverture, cloture) = (moment(f.ouverture_le), moment(f.cloture_le));
    let signature = RwSignal::new(f.signature_requise);
    let en_ligne = RwSignal::new(f.inscription_en_ligne);
    let public = RwSignal::new(f.catalogue_public);
    // Sans la liste des niveaux (nouvelle offre), elle se règle après la création.
    let coches: Vec<(String, RwSignal<bool>)> = niveaux
        .iter()
        .map(|n| (n.clone(), RwSignal::new(f.niveaux.contains(n))))
        .collect();
    let niveaux_coches = StoredValue::new(coches.clone());
    let niveaux_avant = StoredValue::new(f.niveaux.clone());
    let enregistrer = Callback::new(move |_| {
        let lire = |s: RwSignal<String>| lire_publication(&s.get_untracked()).map(paris_vers_utc);
        let niveaux = niveaux_coches.with_value(|c| {
            if c.is_empty() {
                niveaux_avant.get_value()
            } else {
                c.iter()
                    .filter(|(_, coche)| coche.get_untracked())
                    .map(|(n, _)| n.clone())
                    .collect()
            }
        });
        let b = PartOffreBody {
            titre: titre.get_untracked(),
            partenaire: partenaire.get_untracked(),
            resume: resume.get_untracked(),
            description: description.get_untracked(),
            categorie: categorie.get_untracked(),
            niveaux,
            tarif: tarif.get_untracked(),
            contact: contact.get_untracked(),
            engagement: engagement.get_untracked(),
            signature_requise: signature.get_untracked(),
            questions: lignes(&questions.get_untracked()),
            places_max: places.get_untracked().trim().parse().ok(),
            ouverture_le: lire(ouverture),
            cloture_le: lire(cloture),
            inscription_en_ligne: en_ligne.get_untracked(),
            catalogue_public: public.get_untracked(),
            destinataires: destinataires
                .get_untracked()
                .split([',', ';'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        };
        geste(notifications, recharger, "Offre enregistrée.", async move {
            match id {
                Some(id) => session::client().modifier_partenariat(id, &b).await,
                None => session::client().creer_partenariat(&b).await.map(|_| ()),
            }
        });
    });
    view! {
        <details open=id.is_none()>
            <summary>{if id.is_some() { "Modifier la fiche" } else { "Nouvelle offre" }}</summary>
            <ChampTexte id="pa-titre" libelle="Titre" valeur=titre requis=true/>
            <ChampTexte id="pa-partenaire" libelle="Partenaire" valeur=partenaire/>
            <ChampTexte id="pa-categorie" libelle="Catégorie (sport, langues, orientation…)" valeur=categorie/>
            <ChampTexte id="pa-resume" libelle="Résumé" valeur=resume/>
            <ZoneTexte id="pa-description" libelle="Description" valeur=description/>
            <ZoneTexte id="pa-tarif" libelle="Tarif" valeur=tarif/>
            <ZoneTexte id="pa-contact" libelle="Contacts affichés" valeur=contact/>
            {(!coches.is_empty()).then(|| view! {
                <fieldset>
                    <legend>"Niveaux visés (aucun coché : tous)"</legend>
                    {coches.into_iter().enumerate().map(|(n, (nom, c))| view! {
                        <Case id=format!("pa-niveau-{n}") libelle=nom coche=c/>
                    }).collect_view()}
                </fieldset>
            })}
            <Case id="pa-en-ligne" libelle="Les familles s'inscrivent en ligne" coche=en_ligne/>
            <Case id="pa-public" libelle="Visible dans le catalogue public" coche=public/>
            <ChampTexte id="pa-places" libelle="Nombre de places (vide : sans limite)" valeur=places genre="number"/>
            <ChampTexte id="pa-ouverture" libelle="Inscriptions à partir du (facultatif)" valeur=ouverture genre="datetime-local"/>
            <ChampTexte id="pa-cloture" libelle="Inscriptions jusqu'au (facultatif)" valeur=cloture genre="datetime-local"/>
            <ZoneTexte id="pa-questions" libelle="Questions aux familles, une par ligne" valeur=questions/>
            <ZoneTexte id="pa-engagement" libelle="Engagement à accepter (vide : aucun)" valeur=engagement/>
            <Case id="pa-signature" libelle="Demander une signature (prénom et nom)" coche=signature/>
            <ChampTexte id="pa-dest" libelle="Adresses prévenues à chaque inscription (facultatif)" valeur=destinataires/>
            <Bouton on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Suivi(offre: PartOffreDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = offre.id;
    let detail = LocalResource::new(move || async move { session::client().partenariat(id).await });
    let relire = Callback::new(move |_| detail.refetch());
    let statut = move |s: &'static str, message: &'static str| {
        Callback::new(move |_| {
            geste(notifications, recharger, message, async move {
                session::client().statut_partenariat(id, s).await
            })
        })
    };
    let supprimer = Callback::new(move |_| {
        geste(notifications, recharger, "Offre effacée.", async move {
            session::client().supprimer_partenariat(id).await
        })
    });
    let publiee = offre.statut == "publie";
    let fiche = StoredValue::new(offre.clone());
    view! {
        <p>
            {if publiee {
                view! { <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=statut("brouillon", "Offre retirée.")>"Retirer"</Bouton> }.into_any()
            } else {
                view! { <Bouton taille=Taille::Compacte on_click=statut("publie", "Offre publiée.")>"Publier"</Bouton> }.into_any()
            }}
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=statut("archive", "Offre archivée.")>"Archiver"</Bouton>
            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=supprimer>"Effacer (sans inscription)"</Bouton>
            <a href=adresse_export_partenariat(id)>"Export tableur"</a>
        </p>
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des inscriptions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=relire/> }.into_any(),
            Some(Ok(d)) => view! {
                <Reglages offre=Some(fiche.get_value()) niveaux=d.niveaux.clone() recharger=recharger/>
                <Dates offre=id dates=d.dates.clone() relire=relire/>
                <Inscriptions detail=d relire=relire/>
                <super::convention::ConventionOffre offre=id/>
            }.into_any(),
        }}
    }
}

#[component]
fn Dates(offre: Uuid, dates: Vec<PartDateDto>, relire: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let t = || RwSignal::new(String::new());
    let (titre, debut, fin, lieu, places) = (t(), t(), t(), t(), t());
    let nature = RwSignal::new("reunion".to_string());
    let ajouter = Callback::new(move |_| {
        let lire = |s: RwSignal<String>| lire_publication(&s.get_untracked()).map(paris_vers_utc);
        let (Some(d), Some(f)) = (lire(debut), lire(fin)) else {
            notifications.info("Indiquez le début et la fin.");
            return;
        };
        let b = PartDateBody {
            nature: nature.get_untracked(),
            titre: titre.get_untracked(),
            debut: d,
            fin: f,
            lieu: lieu.get_untracked(),
            places: places.get_untracked().trim().parse().ok(),
        };
        geste(notifications, relire, "Date ajoutée.", async move {
            session::client().ajouter_date_partenariat(offre, &b).await
        });
    });
    view! {
        <details>
            <summary>{format!("Réunions et créneaux ({})", dates.len())}</summary>
            <ul>
                {dates.into_iter().map(|d| {
                    let did = d.id;
                    let annuler = Callback::new(move |_| {
                        geste(notifications, relire, "Date annulée, familles prévenues.", async move {
                            session::client().annuler_date_partenariat(did).await
                        })
                    });
                    let creneau = d.nature == "creneau";
                    view! {
                        <li>
                            {format!(
                                "{} : {} {} {}{}{}",
                                if creneau { "Créneau" } else { "Réunion" },
                                date_heure_paris(d.debut),
                                d.titre,
                                d.lieu,
                                if creneau { format!(" ({}{})", d.pris, d.places.map(|p| format!("/{p}")).unwrap_or_default()) } else { String::new() },
                                if d.annule { " — annulé" } else { "" },
                            )}" "
                            {(!d.annule).then(|| view! {
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=annuler>"Annuler"</Bouton>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Selection id="pa-nature" libelle="Nature" valeur=nature options=vec![
                ("reunion".to_string(), "Réunion d'information".to_string()),
                ("creneau".to_string(), "Créneau à choisir".to_string()),
            ]/>
            <ChampTexte id="pa-date-titre" libelle="Intitulé" valeur=titre/>
            <ChampTexte id="pa-date-debut" libelle="Début (heure de Paris)" valeur=debut genre="datetime-local"/>
            <ChampTexte id="pa-date-fin" libelle="Fin" valeur=fin genre="datetime-local"/>
            <ChampTexte id="pa-date-lieu" libelle="Lieu" valeur=lieu/>
            <ChampTexte id="pa-date-places" libelle="Places du créneau (vide : sans limite)" valeur=places genre="number"/>
            <Bouton on_click=ajouter>"Ajouter"</Bouton>
        </details>
    }
}

#[component]
fn Inscriptions(detail: PartDetailDto, relire: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = detail.offre.id;
    let classes: Vec<(String, RwSignal<bool>)> = detail
        .classes
        .iter()
        .map(|c| (c.clone(), RwSignal::new(false)))
        .collect();
    let choix = StoredValue::new(classes.clone());
    let inscrire = Callback::new(move |_| {
        let b = PartLotBody {
            classes: choix
                .get_value()
                .into_iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(n, _)| n)
                .collect(),
            eleves: vec![],
        };
        geste(notifications, relire, "Élèves inscrits.", async move {
            session::client()
                .inscrire_lot_partenariat(id, &b)
                .await
                .map(|_| ())
        });
    });
    let questions = StoredValue::new(detail.offre.fiche.questions.clone());
    let creneaux: Vec<(String, String)> = detail
        .dates
        .iter()
        .filter(|d| d.nature == "creneau" && !d.annule)
        .map(|d| {
            (
                d.id.to_string(),
                format!("{} {}", date_heure_paris(d.debut), d.titre),
            )
        })
        .collect();
    let creneaux = StoredValue::new(creneaux);
    view! {
        <h3>{format!("Inscriptions ({})", detail.inscriptions.len())}</h3>
        {(detail.masques > 0).then(|| view! { <p>{format!("{} élève(s) non affiché(s).", detail.masques)}</p> })}
        {detail.inscriptions.into_iter().map(|i| view! {
            <Ligne inscription=i questions=questions creneaux=creneaux relire=relire/>
        }).collect_view()}
        <details>
            <summary>"Inscrire des classes (200 élèves au plus)"</summary>
            {classes.into_iter().enumerate().map(|(n, (nom, c))| view! {
                <Case id=format!("pa-classe-{n}") libelle=nom coche=c/>
            }).collect_view()}
            <Bouton on_click=inscrire>"Inscrire"</Bouton>
        </details>
    }
}

#[component]
fn Ligne(
    inscription: PartInscriptionDto,
    questions: StoredValue<Vec<String>>,
    creneaux: StoredValue<Vec<(String, String)>>,
    relire: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let i = inscription;
    let id = i.id;
    let statut = RwSignal::new(i.statut.clone());
    let paiement = RwSignal::new(i.paiement.clone());
    let creneau = RwSignal::new(i.creneau_id.map(|c| c.to_string()).unwrap_or_default());
    let note = RwSignal::new(i.note.clone());
    let decider = move |b: PartDecisionBody| {
        geste(
            notifications,
            relire,
            "Inscription mise à jour.",
            async move { session::client().decider_partenariat(id, &b).await },
        );
    };
    let valider = Callback::new(move |_| {
        decider(PartDecisionBody {
            statut: Some("validee".into()),
            ..Default::default()
        })
    });
    let enregistrer = Callback::new(move |_| {
        decider(PartDecisionBody {
            statut: Some(statut.get_untracked()),
            paiement: Some(paiement.get_untracked()),
            creneau_id: creneau.get_untracked().parse().ok(),
            note: Some(note.get_untracked()),
        })
    });
    let options = |l: &[&str], f: fn(&str) -> &'static str| -> Vec<(String, String)> {
        l.iter()
            .map(|v| (v.to_string(), f(v).to_string()))
            .collect()
    };
    let choix_creneaux = creneaux.get_value();
    let soumise = i.statut == "soumise";
    let reponses: Vec<(String, String)> = questions
        .get_value()
        .into_iter()
        .zip(i.reponses.clone())
        .collect();
    view! {
        <details>
            <summary>{format!(
                "{} {} : {}, {}",
                i.eleve,
                i.classe,
                libelle_statut_inscription(&i.statut),
                libelle_paiement(&i.paiement),
            )}</summary>
            {reponses.into_iter().map(|(q, r)| view! { <p><strong>{q}</strong>" "{r}</p> }).collect_view()}
            {(!i.signature.is_empty()).then(|| view! { <p>{format!("Signé : {}", i.signature)}</p> })}
            {(!i.engagement_texte.is_empty()).then(|| view! { <p>{format!("Engagement accepté : {}", i.engagement_texte)}</p> })}
            {(!i.contact_email.is_empty()).then(|| view! { <p>{format!("Suivi envoyé à {}", i.contact_email)}</p> })}
            {soumise.then(|| view! { <Bouton taille=Taille::Compacte on_click=valider>"Valider"</Bouton> })}
            <Selection id=format!("pa-st-{id}") libelle="Décision" valeur=statut
                options=options(&["soumise", "validee", "refusee", "annulee"], libelle_statut_inscription)/>
            <Selection id=format!("pa-pa-{id}") libelle="Paiement" valeur=paiement
                options=options(&["attente", "regle", "exonere", "rembourse"], libelle_paiement)/>
            {(!choix_creneaux.is_empty()).then(|| {
                let mut o = vec![(String::new(), "Sans créneau".to_string())];
                o.extend(choix_creneaux.clone());
                view! { <Selection id=format!("pa-cr-{id}") libelle="Créneau" valeur=creneau options=o/> }
            })}
            <ChampTexte id=format!("pa-note-{id}") libelle="Message visible par la famille" valeur=note/>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
}
