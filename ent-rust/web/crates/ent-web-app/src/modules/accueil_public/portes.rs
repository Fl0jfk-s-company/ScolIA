//! `/web/portes-ouvertes-equipe` : éditions, créneaux, planning du jour, pointage, équipe, avis et export.
//! Gestion : `inscriptions.gerer` ; le jour J : aussi `accueil.visiteurs`.

use ent_web_api::types_accueil_public::*;
use ent_web_api::{adresse_export_portes_ouvertes, adresse_planning_portes_ouvertes, ApiError};
use ent_web_ui::{
    use_notifications, AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide,
    Selection, Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::geste;
use super::modele::{adresses_saisies, cycles_saisis, jour_saisi, libelle_statut, nombre_saisi};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_complete;

#[component]
pub fn PageEquipePortesOuvertes() -> impl IntoView {
    let editions = LocalResource::new(|| async { session::client().po_editions().await });
    let recharger = Callback::new(move |_| editions.refetch());
    let choisie = RwSignal::new(String::new());
    view! {
        <Title text="Portes ouvertes"/>
        <EnTetePage titre="Portes ouvertes" sous_titre="Inscriptions, planning du jour et avis".to_string()/>
        <p>"Page publique à diffuser : "<a href="/web/portes-ouvertes">"/web/portes-ouvertes"</a></p>
        {move || match editions.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des éditions…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé à l'équipe d'accueil et aux inscriptions."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) => {
                let mut choix: Vec<(String, String)> = l.iter().map(|e| (
                    e.id.to_string(),
                    format!("{} — {} ({})", e.reglages.titre, date_complete(e.reglages.jour), libelle_statut(&e.statut)),
                )).collect();
                if choisie.get_untracked().is_empty() {
                    choisie.set(choix.first().map(|c| c.0.clone()).unwrap_or_default());
                }
                choix.push((String::new(), "Nouvelle édition".into()));
                let vide = l.is_empty();
                let l = StoredValue::new(l);
                view! {
                    {vide.then(|| view! { <EtatVide titre="Aucune édition" message="Créez la première ci-dessous."/> })}
                    <Selection id="po-edition" libelle="Édition" valeur=choisie options=choix/>
                    {move || {
                        let id = choisie.get().parse::<Uuid>().ok();
                        let e = l.with_value(|l| l.iter().find(|e| Some(e.id) == id).cloned());
                        view! {
                            {e.clone().map(|e| view! { <Planning edition=e recharger=recharger/> })}
                            <Reglages edition=e recharger=recharger/>
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Planning(edition: PoEditionDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = edition.id;
    let planning =
        LocalResource::new(move || async move { session::client().po_planning(id).await });
    let relire = Callback::new(move |_| planning.refetch());
    // Les créneaux dépliés le restent quand un pointage relit le planning.
    let ouverts = RwSignal::new(Vec::<Uuid>::new());
    let archiver = RwSignal::new(false);
    let statut = move |s: &'static str| {
        Callback::new(move |_| {
            geste(notifications, recharger, async move {
                session::client().statut_po_edition(id, s).await
            })
        })
    };
    let avis = move |cible: &'static str| {
        Callback::new(move |_| {
            geste(notifications, relire, async move {
                session::client().demander_avis_po(id, cible).await
            })
        })
    };
    let t = |v: &str| RwSignal::new(v.to_string());
    let (de, a, duree, cycles) = (t("09:00"), t("12:00"), t("30"), t("Collège:20"));
    let grille = Callback::new(move |_| {
        let b = PoGrilleBody {
            de: de.get_untracked(),
            a: a.get_untracked(),
            duree_min: nombre_saisi(&duree.get_untracked(), 30),
            cycles: cycles_saisis(&cycles.get_untracked())
                .into_iter()
                .map(|(cycle, places)| PoCyclePlaces { cycle, places })
                .collect(),
        };
        geste(notifications, relire, async move {
            session::client().grille_po(id, &b).await
        });
    });
    let (nouveau_jour, nouveau_titre) = (t(""), RwSignal::new(edition.reglages.titre.clone()));
    let reconduire = Callback::new(move |_| {
        let Some(jour) = jour_saisi(&nouveau_jour.get_untracked()) else {
            notifications.info("Choisissez la nouvelle date.");
            return;
        };
        let b = PoReconduireBody {
            jour,
            titre: nouveau_titre.get_untracked(),
        };
        geste(notifications, recharger, async move {
            session::client()
                .reconduire_po(id, &b)
                .await
                .map(|_| AccuseDto {
                    message: "Nouvelle édition prête, en brouillon.".into(),
                })
        });
    });
    let archivee = edition.statut == "archivee";
    let bilan = format!(
        "{} inscription(s), {} présent(s){}",
        edition.inscrits,
        edition.venus,
        edition
            .note_moyenne
            .map(|n| format!(", note moyenne {n:.1}/10"))
            .unwrap_or_default()
    );
    view! {
        <section aria-labelledby="po-planning" class="pile">
            <h2 id="po-planning">"Planning"</h2>
            <p>{bilan}</p>
            <p>
                <a href=adresse_planning_portes_ouvertes(id)>"Planning à imprimer (PDF)"</a>" · "
                <a href=adresse_export_portes_ouvertes(id)>"Export tableur"</a>
            </p>
            <Confirmation ouvert=archiver id="po-archiver" titre="Archiver ces portes ouvertes ?"
                message="Elles ne pourront plus être rouvertes ni modifiées." libelle_confirmer="Archiver" danger=true
                on_confirmer=Callback::new(move |()| { archiver.set(false); statut("archivee").run(()); })/>
            {(!archivee).then(|| view! {
                <p>
                    <Bouton taille=Taille::Compacte on_click=statut("ouverte")>"Ouvrir les inscriptions"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=statut("close")>"Fermer les inscriptions"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| archiver.set(true))>"Archiver (définitif)"</Bouton>
                </p>
                <p>
                    "Demander un avis : "
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=avis("venus")>"aux présents"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=avis("absents")>"aux absents"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=avis("tous")>"à tous"</Bouton>
                </p>
            })}
            {move || match planning.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du planning…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=relire/> }.into_any(),
                Some(Ok(p)) => view! {
                    {p.creneaux.into_iter().map(|c| view! { <Creneau creneau=c ouverts=ouverts recharger=relire/> }).collect_view()}
                }.into_any(),
            }}
            <details>
                <summary>"Créer ou compléter la grille des créneaux"</summary>
                <ChampTexte id="po-de" libelle="De" valeur=de genre="time"/>
                <ChampTexte id="po-a" libelle="À" valeur=a genre="time"/>
                <ChampTexte id="po-duree" libelle="Durée d'une visite (minutes)" valeur=duree genre="number"/>
                <ChampTexte id="po-cycles" libelle="Places par cycle (ex. Collège:20, Lycée:15)" valeur=cycles/>
                <Bouton on_click=grille>"Générer"</Bouton>
            </details>
            <details>
                <summary>"Préparer l'édition suivante avec les mêmes créneaux"</summary>
                <ChampTexte id="po-nj" libelle="Nouvelle date" valeur=nouveau_jour genre="date"/>
                <ChampTexte id="po-nt" libelle="Titre" valeur=nouveau_titre/>
                <Bouton on_click=reconduire>"Créer"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Creneau(
    creneau: PoCreneauPlanningDto,
    ouverts: RwSignal<Vec<Uuid>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let id = creneau.id;
    let t = || RwSignal::new(String::new());
    let (nom, prenom, telephone, membre) = (t(), t(), t(), t());
    let role = RwSignal::new("ambassadeur".to_string());
    let ajouter = Callback::new(move |_| {
        let b = PoInscriptionBody {
            creneau_id: id,
            nom: nom.get_untracked(),
            prenom: prenom.get_untracked(),
            telephone: telephone.get_untracked(),
            nb_personnes: 1,
            ..Default::default()
        };
        geste(notifications, recharger, async move {
            session::client().ajouter_po_visiteur(&b).await
        });
    });
    let affecter = Callback::new(move |_| {
        let b = PoAffectationBody {
            role: role.get_untracked(),
            nom: membre.get_untracked(),
        };
        geste(notifications, recharger, async move {
            session::client().affecter_po(id, &b).await
        });
    });
    let supprimer = Callback::new(move |_| {
        geste(notifications, recharger, async move {
            session::client().supprimer_po_creneau(id).await
        })
    });
    let vide = creneau.visiteurs.is_empty();
    view! {
        <details open=ouverts.with_untracked(|o| o.contains(&id))>
            <summary on:click=move |_| ouverts.update(|o| match o.iter().position(|x| *x == id) {
                Some(i) => { o.remove(i); }
                None => o.push(id),
            })>{format!("{} — {} : {} place(s) libre(s) sur {}", creneau.heure, creneau.cycle, creneau.restantes, creneau.places)}</summary>
            <ul>{creneau.visiteurs.into_iter().map(|v| {
                let vid = v.id;
                let agir = move |a: &'static str| Callback::new(move |_| geste(notifications, recharger, async move {
                    session::client().agir_po_visiteur(vid, a).await
                }));
                let annule = v.statut == "annule";
                let venu = v.statut == "venu";
                view! { <li>
                    {format!("{} {} — {} pers. {} {}", v.nom, v.prenom, v.nb_personnes, v.telephone, v.niveau_enfant)}" "
                    <Badge libelle=libelle_statut(&v.statut) ton=if venu { TonEtat::Ok } else { TonEtat::Neutre }/>
                    {(!annule).then(|| view! {
                        <Bouton taille=Taille::Compacte on_click=agir(if venu { "inscrit" } else { "venu" })>{if venu { "Retirer le pointage" } else { "Pointer" }}</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=agir("renvoyer")>"Renvoyer la confirmation"</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=agir("annuler")>"Annuler"</Bouton>
                    })}
                </li> }
            }).collect_view()}</ul>
            <p>"Ajouter un visiteur sans rendez-vous (accepté même si c'est complet) :"</p>
            <ChampTexte id=format!("v-nom-{id}") libelle="Nom" valeur=nom/>
            <ChampTexte id=format!("v-prenom-{id}") libelle="Prénom" valeur=prenom/>
            <ChampTexte id=format!("v-tel-{id}") libelle="Téléphone" valeur=telephone genre="tel"/>
            <Bouton taille=Taille::Compacte on_click=ajouter>"Ajouter"</Bouton>
            <p>"Équipe du créneau :"</p>
            <ul>{creneau.equipe.into_iter().map(|a| {
                let aid = a.id;
                let retirer = Callback::new(move |_| geste(notifications, recharger, async move {
                    session::client().retirer_po_equipe(aid).await
                }));
                view! { <li>{format!("{} ({})", a.nom, a.role)}" "<Bouton taille=Taille::Compacte variante=Variante::Discret on_click=retirer>"Retirer"</Bouton></li> }
            }).collect_view()}</ul>
            <Selection id=format!("v-role-{id}") libelle="Rôle" valeur=role options=vec![
                ("ambassadeur".into(), "Élève ambassadeur".into()),
                ("professeur".into(), "Professeur".into()),
                ("personnel".into(), "Personnel".into()),
            ]/>
            <ChampTexte id=format!("v-membre-{id}") libelle="Nom" valeur=membre/>
            <Bouton taille=Taille::Compacte on_click=affecter>"Affecter"</Bouton>
            {vide.then(|| view! { <p><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=supprimer>"Retirer ce créneau"</Bouton></p> })}
        </details>
    }
}

#[component]
fn Reglages(edition: Option<PoEditionDto>, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = edition.as_ref().map(|e| e.id);
    if edition.as_ref().is_some_and(|e| e.statut == "archivee") {
        return ().into_any();
    }
    let d = edition.map(|e| e.reglages).unwrap_or(PoEditionBody {
        titre: "Portes ouvertes".into(),
        max_personnes: 4,
        conservation_mois: 12,
        ..Default::default()
    });
    let t = |v: String| RwSignal::new(v);
    let jour = t(id.map(|_| d.jour.to_string()).unwrap_or_default());
    let (titre, adresse, plan) = (t(d.titre), t(d.adresse), t(d.plan_url));
    let (telephone, accueil) = (t(d.telephone), t(d.texte_accueil));
    let destinataires = t(d.destinataires.join(", "));
    let max = t(d.max_personnes.to_string());
    let conservation = t(d.conservation_mois.to_string());
    let enregistrer = Callback::new(move |_| {
        let Some(j) = jour_saisi(&jour.get_untracked()) else {
            notifications.info("Choisissez la date.");
            return;
        };
        let b = PoEditionBody {
            titre: titre.get_untracked(),
            jour: j,
            adresse: adresse.get_untracked(),
            plan_url: plan.get_untracked(),
            telephone: telephone.get_untracked(),
            texte_accueil: accueil.get_untracked(),
            destinataires: adresses_saisies(&destinataires.get_untracked()),
            max_personnes: nombre_saisi(&max.get_untracked(), 4),
            conservation_mois: nombre_saisi(&conservation.get_untracked(), 12),
        };
        geste(notifications, recharger, async move {
            session::client()
                .regler_po_edition(id, &b)
                .await
                .map(|_| AccuseDto {
                    message: "Édition enregistrée.".into(),
                })
        });
    });
    view! {
        <details open=id.is_none()>
            <summary>"Date, lieu et textes"</summary>
            <ChampTexte id="e-titre" libelle="Titre" valeur=titre/>
            <ChampTexte id="e-jour" libelle="Date" valeur=jour genre="date"/>
            <ChampTexte id="e-adresse" libelle="Adresse" valeur=adresse/>
            <ChampTexte id="e-plan" libelle="Lien vers le plan d'accès (https)" valeur=plan genre="url"/>
            <ChampTexte id="e-tel" libelle="Téléphone" valeur=telephone genre="tel"/>
            <ZoneTexte id="e-texte" libelle="Texte d'accueil" valeur=accueil/>
            <ChampTexte id="e-dest" libelle="Prévenir à chaque inscription (adresses séparées par des virgules)" valeur=destinataires/>
            <ChampTexte id="e-max" libelle="Personnes au plus par inscription" valeur=max genre="number"/>
            <ChampTexte id="e-conserv" libelle="Effacer les visiteurs après (mois)" valeur=conservation genre="number"/>
            <Bouton on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
    .into_any()
}
