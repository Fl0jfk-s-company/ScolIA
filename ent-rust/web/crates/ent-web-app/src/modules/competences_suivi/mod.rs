//! **Suivi des compétences d'un élève** (socle 22, lots C2 et C3a ; `22_COMPETENCES.md` §17.2 CMP-125, CMP-128,
//! CMP-129, CMP-140 à CMP-142, §18 R-C1, R-C5, R-C6, R-C7).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Choisir un élève | `/web/competences/eleves` | personnel (le serveur ne rend un élève qu'à qui a le droit de l'évaluer) |
//! | Un élève : positionnements (saisie, correction, annulation, historique) et synthèses de période | `/web/competences/eleves/:id` | droit `competences.evaluer` sur l'élève |
//!
//! Règles d'écran : le serveur décide de tout (période ouverte, échelle de l'élève, version en vigueur, qui peut
//! annuler) ; l'écran ne propose que ce qui est possible, contrôle la saisie avec les mêmes listes fermées et traduit le
//! refus du serveur. « Absent » et « dispensé » ne se saisissent pas (ils viennent de l'évaluation, R-C5) ; une
//! synthèse n'est jamais posée d'office : la proposition calculée est montrée avec son explication, le professeur la
//! reprend ou choisit. Un positionnement ne se supprime pas : il se corrige (nouvelle version, même jour) ou
//! s'annule avec un motif codé, et son historique reste lisible. Aucune réponse n'est gardée (`no-store`).

pub mod modele;

use ent_types::competences::{EchelleDto, ReferentielDto, VersionDetailDto};
use ent_types::competences_suivi::{PositionnementDto, SyntheseDto};
use ent_types::evaluations::PeriodeNotesDto;
use ent_types::structure_offre::MatiereDto;
use ent_web_api::competences_c3c::ProjetEleve;
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, OptionSegment,
    Segmente, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits;
use crate::noyau::droits::Droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};
use modele::{
    aide_echelle, classer, decompte, echelle_imposee, echelle_synthese, elements_positionnables,
    libelle_motif_non_evaluable, libelle_source, libelle_statut, lignes_famille, niveau_propose,
    options_echelles, options_elements, options_motifs, options_motifs_non_evaluable,
    options_niveaux, options_statuts, options_statuts_synthese, peut_annuler, phrase_famille,
    phrase_positionnement, phrase_proposition, phrase_synthese, verifier_positionnement,
    verifier_synthese, ErreursPositionnement, ErreursSynthese, STATUT_NON_EVALUABLE,
    STATUT_POSITIONNE, STATUT_SYNTHESE_VALIDE,
};

const RACINE: &str = "/web/competences";

fn ton_statut(statut: &str, annule: bool) -> TonEtat {
    if annule {
        return TonEtat::Neutre;
    }
    match statut {
        "positionne" => TonEtat::Ok,
        "non_evaluable" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

// ───────────────────────────── Choisir un élève ─────────────────────────────

#[component]
pub fn PageChoixEleve() -> impl IntoView {
    let navigate = use_navigate();
    let choisir = Callback::new(move |(id, _): (Uuid, String)| {
        navigate(&format!("{RACINE}/eleves/{id}"), Default::default());
    });
    view! {
        <Title text="Compétences des élèves"/>
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Compétences des élèves".to_string()
            sous_titre="Positionner un élève sur les éléments du référentiel, puis poser la synthèse de la période.".to_string()
        />
        <p><a href=crate::noyau::navigation::COMPETENCES>"Lire les référentiels de compétences"</a></p>
        <Alerte
            niveau=Niveau::Info
            titre="Vous ne voyez que les élèves que vous avez le droit d'évaluer. Les familles et les élèves ne lisent un positionnement qu'après la publication du bulletin de la période."
        />
        <section class="cmpsv-section" aria-labelledby="cmpsv-chercher">
            <h2 id="cmpsv-chercher" class="vs-section-titre">"Chercher un élève"</h2>
            <RechercheEleve id="cmpsv-recherche" libelle="Élève (nom ou prénom)" action="Voir les compétences de" on_choisir=choisir/>
        </section>
    }
}

// ───────────────────────────── Un élève ─────────────────────────────

#[component]
pub fn PageSuiviEleve() -> AnyView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    // Familles et élèves : lecture seule de ce qui est publié ; le serveur reste juge (lien « voir les notes »).
    // Les droits sont vides tant que la session n'a pas répondu (ouverture directe de l'adresse) : on attend.
    let droits = use_droits();
    let famille = Memo::new(move |_| {
        let d = droits.get();
        (d != Droits::default()).then_some(d.portail_famille || d.mes_absences)
    });
    view! {
        {move || match famille.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement…"/> }.into_any(),
            Some(true) => view! {
                <Title text="Compétences"/>
                {move || match id() {
                    Some(e) => view! { <VueFamille eleve=e/> }.into_any(),
                    None => view! { <EtatVide titre="Élève introuvable" message="Adresse invalide."/> }.into_any(),
                }}
            }.into_any(),
            Some(false) => suivi_personnel(id),
        }}
    }
    .into_any()
}

fn suivi_personnel(id: impl Fn() -> Option<Uuid> + Copy + Send + Sync + 'static) -> AnyView {
    // Le libellé suffit pour titrer l'écran : la fiche complète ne s'ouvre pas ici (elle journalise la consultation).
    let fiche = LocalResource::new(move || async move {
        match id() {
            Some(i) => {
                let l = session::client().messagerie_libelles_eleves(&[i]).await?;
                l.into_iter()
                    .find(|x| x.id == i)
                    .map(|x| (i, x.label))
                    .ok_or_else(|| ApiError::Introuvable("élève".into()))
            }
            None => Err(ApiError::Introuvable("identifiant invalide".into())),
        }
    });
    view! {
        <Title text="Compétences d'un élève"/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de l'élève…"/> }.into_any(),
            // Un élève absent, d'un autre établissement ou protégé donne le même écran (jamais « refusé »).
            Some(Err(ApiError::Introuvable(_))) | Some(Err(ApiError::Interdit(_))) => view! {
                <EtatVide titre="Élève introuvable" message="Il n'existe pas, ou vous n'avez pas le droit de l'évaluer.">
                    <LienBouton href=format!("{RACINE}/eleves") variante=Variante::Secondaire>"Chercher un élève"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok((eleve, libelle))) => view! { <VueEleve eleve=eleve titre=libelle/> }.into_any(),
        }}
    }
    .into_any()
}

// ───────────────────────────── Famille et élève (lecture) ─────────────────────────────

#[component]
fn VueFamille(eleve: Uuid) -> impl IntoView {
    // Pas de référentiel national ici : il est réservé au personnel, et le serveur donne déjà le libellé du niveau.
    let liste = LocalResource::new(move || async move {
        session::client().cmpsv_positionnements(eleve, None).await
    });
    view! {
        <EnTetePage
            surtitre="Compétences".to_string()
            titre="Compétences travaillées".to_string()
            sous_titre="Ce que l'équipe pédagogique a observé, en mots.".to_string()
        />
        <Alerte
            niveau=Niveau::Info
            titre="Les observations apparaissent après la publication du bulletin de la période. Ce ne sont pas des notes : elles disent où en est l'élève sur chaque compétence."
        />
        {move || match liste.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let l = lignes_famille(l);
                if l.is_empty() {
                    view! { <EtatVide titre="Rien n'est encore publié" message="Aucune observation n'est publiée pour le moment."/> }.into_any()
                } else {
                    view! {
                        <ul class="cmpsv-liste">
                            {l.into_iter().map(|p| view! { <li>{phrase_famille(&p, &[])}</li> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
            _ => view! { <Squelette lignes=4 libelle="Chargement des compétences…"/> }.into_any(),
        }}
    }
}

#[component]
fn VueEleve(eleve: Uuid, titre: String) -> impl IntoView {
    let section = RwSignal::new("positionnements".to_string());
    let national = LocalResource::new(|| async { session::client().cmp_national().await });
    view! {
        <EnTetePage surtitre="Compétences".to_string() titre=titre sous_titre="Positionnements et synthèses de période.".to_string()>
            <LienBouton href=format!("{RACINE}/eleves") variante=Variante::Secondaire>"Autre élève"</LienBouton>
        </EnTetePage>
        <Segmente
            nom="cmpsv-section"
            legende="Section"
            options=vec![
                OptionSegment::new("positionnements", "Positionnements"),
                OptionSegment::new("syntheses", "Synthèses de période"),
                OptionSegment::new("projets", "Projets"),
                OptionSegment::new("apercu", "Aperçu famille"),
            ]
            valeur=section
        />
        {move || match national.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des échelles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| national.refetch())/> }.into_any(),
            Some(Ok(n)) => {
                let echelles = StoredValue::new(n.echelles);
                // Chaque section a sa propre ressource : une section masquée ne charge rien.
                match section.get().as_str() {
                    "syntheses" => view! { <SectionSyntheses eleve=eleve echelles=echelles/> }.into_any(),
                    "projets" => view! { <SectionProjets eleve=eleve/> }.into_any(),
                    "apercu" => view! { <SectionApercu eleve=eleve/> }.into_any(),
                    _ => view! { <SectionPositionnements eleve=eleve echelles=echelles/> }.into_any(),
                }
            }
        }}
    }
}

/// CMP-145 : les projets de l'élève et son appréciation dans chacun.
#[component]
fn SectionProjets(eleve: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().proj_eleve(eleve).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des projets…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun projet" message="Cet élève n'est rattaché à aucun projet."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| view! { <AppreciationProjet eleve=eleve p=p ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn AppreciationProjet(eleve: Uuid, p: ProjetEleve, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(p.appreciation.clone().unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let rattachement = p.rattachement_id;
    let envoyer = Callback::new(move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.chars().count() > 1000 {
            erreur.set(Some("1000 caractères au plus.".to_string()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .proj_apprecier(eleve, rattachement, &t)
                .await?;
            Ok("Appréciation enregistrée.".to_string())
        });
    });
    view! {
        <section class="cmpsv-section">
            <h2 class="vs-section-titre">{p.projet.intitule.clone()}</h2>
            <ZoneTexte
                id=format!("cmpsv-proj-{rattachement}")
                libelle="Appréciation de l'élève dans ce projet".to_string()
                valeur=texte
                erreur=Signal::derive(move || erreur.get())
            />
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer"</Bouton>
        </section>
    }
}

/// CMP-149 : l'aperçu avant publication, marqué comme tel.
#[component]
fn SectionApercu(eleve: Uuid) -> impl IntoView {
    let projets =
        LocalResource::new(move || async move { session::client().proj_eleve(eleve).await });
    let liste =
        LocalResource::new(
            move || async move { session::client().cmpsv_apercu_famille(eleve).await },
        );
    view! {
        <Alerte
            niveau=Niveau::Avertissement
            titre="Aperçu : voici comment la famille lira ces observations une fois publiées. Rien n'est publié par cette page."
        />
        {move || projets.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="cmpsv-section" aria-label="Projets">
                <h2 class="vs-section-titre">"Projets"</h2>
                <ul class="cmpsv-liste">
                    {l.into_iter().map(|p| view! { <li>{match p.appreciation {
                        Some(a) => format!("{} : {a}", p.projet.intitule),
                        None => p.projet.intitule,
                    }}</li> }).collect_view()}
                </ul>
            </section>
        })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'aperçu…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let l = lignes_famille(l);
                if l.is_empty() {
                    view! { <EtatVide titre="Rien à montrer" message="Aucune observation n'est saisie pour cet élève."/> }.into_any()
                } else {
                    view! {
                        <section class="cmpsv-section" aria-label="Aperçu de la vue famille">
                            <Badge libelle="Aperçu, non publié" ton=TonEtat::Avertissement/>
                            <ul class="cmpsv-liste">
                                {l.into_iter().map(|p| view! { <li>{phrase_famille(&p, &[])}</li> }).collect_view()}
                            </ul>
                        </section>
                    }.into_any()
                }
            }
        }}
    }
}

// ───────────────────────────── Positionnements ─────────────────────────────

#[component]
fn SectionPositionnements(eleve: Uuid, echelles: StoredValue<Vec<EchelleDto>>) -> impl IntoView {
    let recharge = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = recharge.get();
        async move { session::client().cmpsv_positionnements(eleve, None).await }
    });
    let historique_de = RwSignal::new(None::<PositionnementDto>);
    let annulation_de = RwSignal::new(None::<PositionnementDto>);
    let correction_de = RwSignal::new(None::<PositionnementDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        annulation_de.set(None);
        correction_de.set(None);
        recharge.update(|v| *v += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="cmpsv-section" aria-labelledby="cmpsv-liste">
            <h2 id="cmpsv-liste" class="vs-section-titre">"Positionnements de l'élève"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des positionnements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun positionnement" message="Cet élève n'a pas encore été positionné sur un élément du référentiel."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let l = classer(l);
                    let resume = decompte(&l);
                    view! {
                        <p class="texte-attenue">{resume}</p>
                        <TableauPositionnements l=l echelles=echelles historique_de=historique_de annulation_de=annulation_de correction_de=correction_de/>
                    }.into_any()
                }
            }}
        </section>
        {move || annulation_de.get().map(|p| view! { <AnnulerPositionnement p=p annulation_de=annulation_de ecriture=ecriture/> })}
        {move || correction_de.get().map(|p| view! { <CorrigerPositionnement p=p echelles=echelles correction_de=correction_de ecriture=ecriture/> })}
        {move || historique_de.get().map(|p| view! { <Historique p=p echelles=echelles historique_de=historique_de/> })}
        <FormulairePositionner eleve=eleve echelles=echelles ecriture=ecriture/>
    }
}

/// CMP-131 : correction par la direction, motif écrit obligatoire ; la valeur précédente reste à l'historique.
#[component]
fn CorrigerPositionnement(
    p: PositionnementDto,
    echelles: StoredValue<Vec<EchelleDto>>,
    correction_de: RwSignal<Option<PositionnementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let niveau = RwSignal::new(p.niveau_code.clone().unwrap_or_default());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let id = p.id;
    let options = echelles.with_value(|e| {
        let mut v = modele::echelle_imposee(e, p.echelle_code.as_deref())
            .or_else(|| modele::echelle_synthese(e))
            .map(options_niveaux)
            .unwrap_or_default();
        if let Some(premier) = v.first_mut() {
            premier.1 = "Non évalué".to_string();
        }
        v
    });
    let envoyer = Callback::new(move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            erreur.set(Some("Écrivez le motif.".into()));
            return;
        }
        erreur.set(None);
        let n = Some(niveau.get_untracked()).filter(|n| !n.is_empty());
        ecriture.lancer(async move {
            session::client()
                .cmpsv_corriger(id, n.as_deref(), &m)
                .await?;
            Ok("Positionnement corrigé.".to_string())
        });
    });
    view! {
        <section class="cmpsv-section" aria-labelledby="cmpsv-corr">
            <h2 id="cmpsv-corr" class="vs-section-titre">{format!("Corriger « {} »", p.element_libelle)}</h2>
            <p class="texte-attenue">"Possible même après l'arrêt de la période. Le bulletin déjà publié ne change pas."</p>
            <Selection id="cmpsv-corr-niveau" libelle="Niveau" valeur=niveau options=options/>
            <ChampTexte id="cmpsv-corr-motif" libelle="Motif" valeur=motif erreur=Signal::derive(move || erreur.get())/>
            <div class="cmpsv-actions">
                <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Enregistrer la correction"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| correction_de.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn TableauPositionnements(
    l: Vec<PositionnementDto>,
    echelles: StoredValue<Vec<EchelleDto>>,
    historique_de: RwSignal<Option<PositionnementDto>>,
    annulation_de: RwSignal<Option<PositionnementDto>>,
    correction_de: RwSignal<Option<PositionnementDto>>,
) -> impl IntoView {
    let droits = use_droits();
    let session_ctx = session::use_session();
    let direction = Signal::derive(move || {
        droits.track();
        session_ctx.securite.with(|s| {
            s.as_ref().is_some_and(|m| {
                matches!(
                    crate::noyau::droits::Role::depuis(&m.role),
                    Some(crate::noyau::droits::Role::Direction | crate::noyau::droits::Role::Admin)
                )
            })
        })
    });
    view! {
        <table class="ui-tableau cmpsv-tableau">
            <caption class="ui-sr">"Positionnements : élément, date, état, source, version, actions"</caption>
            <thead>
                <tr>
                    <th scope="col">"Élément"</th>
                    <th scope="col">"Date"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Source"</th>
                    <th scope="col">"Version"</th>
                    <th scope="col">"Actions"</th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|p| {
                    let annule = p.annule_le.is_some();
                    let phrase = echelles.with_value(|e| phrase_positionnement(&p, e));
                    let niveau = p.niveau_libelle.clone().or_else(|| p.niveau_code.clone());
                    let etat = match niveau {
                        Some(n) => format!("{} : {n}", libelle_statut(&p.statut)),
                        None => libelle_statut(&p.statut).to_string(),
                    };
                    let ton = ton_statut(&p.statut, annule);
                    // Motif interne d'un « non évaluable » (CC-17) : le serveur ne le rend qu'au personnel.
                    let motif_interne = p.motif_non_evaluable.as_deref().map(|m| libelle_motif_non_evaluable(m).to_string());
                    let annulable = peut_annuler(&p);
                    let p_hist = p.clone();
                    let p_annul = p.clone();
                    let libelle_hist = format!("Historique : {phrase}");
                    let libelle_annul = format!("Annuler : {phrase}");
                    view! {
                        <tr class=if annule { "cmpsv-annule" } else { "" }>
                            <th scope="row">
                                {format!("{} — {}", p.element_code, p.element_libelle)}
                                {p.element_retire.then(|| view! { <span class="texte-attenue">" (élément retiré)"</span> })}
                            </th>
                            <td>{p.date.format("%d/%m/%Y").to_string()}</td>
                            <td>
                                <Badge libelle=etat ton=ton/>
                                {motif_interne.map(|m| view! { <span class="texte-attenue">{format!(" — motif interne : {m}")}</span> })}
                                {annule.then(|| view! { <span class="texte-attenue">" annulé"</span> })}
                            </td>
                            <td>{libelle_source(&p.source)}</td>
                            <td>{p.version}</td>
                            <td class="cmpsv-actions">
                                <Bouton variante=Variante::Secondaire libelle_accessible=libelle_hist
                                    on_click=Callback::new(move |_| historique_de.set(Some(p_hist.clone())))>"Historique"</Bouton>
                                {(!annule).then(|| {
                                    let p = p.clone();
                                    let libelle = format!("Corriger : {phrase}");
                                    move || direction.get().then(|| {
                                        let p = p.clone();
                                        view! {
                                            <Bouton variante=Variante::Secondaire libelle_accessible=libelle.clone()
                                                on_click=Callback::new(move |_| correction_de.set(Some(p.clone())))>"Corriger"</Bouton>
                                        }
                                    })
                                })}
                                {annulable.then(|| view! {
                                    <Bouton variante=Variante::Danger libelle_accessible=libelle_annul
                                        on_click=Callback::new(move |_| annulation_de.set(Some(p_annul.clone())))>"Annuler"</Bouton>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn Historique(
    p: PositionnementDto,
    echelles: StoredValue<Vec<EchelleDto>>,
    historique_de: RwSignal<Option<PositionnementDto>>,
) -> impl IntoView {
    let id = p.id;
    let versions =
        LocalResource::new(move || async move { session::client().cmpsv_historique(id).await });
    view! {
        <section class="cmpsv-section" aria-labelledby="cmpsv-hist">
            <h2 id="cmpsv-hist" class="vs-section-titre">{format!("Historique de « {} »", p.element_libelle)}</h2>
            <p class="texte-attenue">"Une correction n'efface rien : l'ancienne valeur est conservée ici avec son auteur."</p>
            {move || match versions.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="L'historique est réservé au personnel qui évalue cet élève."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! {
                    <EtatVide titre="Aucune ancienne version" message="Ce positionnement n'a jamais été corrigé."/>
                }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="cmpsv-liste">
                        {v.into_iter().map(|x| {
                            let etat = match x.niveau_code.as_deref() {
                                Some(c) => format!("{} : {}", libelle_statut(&x.statut), echelles.with_value(|e| modele::libelle_niveau(e, c))),
                                None => libelle_statut(&x.statut).to_string(),
                            };
                            view! {
                                <li>{format!("Version {} — {} — saisie le {}, remplacée le {}", x.version, etat, date_heure_paris(x.saisi_le), date_heure_paris(x.remplace_le))}</li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| historique_de.set(None))>"Fermer l'historique"</Bouton>
        </section>
    }
}

#[component]
fn AnnulerPositionnement(
    p: PositionnementDto,
    annulation_de: RwSignal<Option<PositionnementDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let id = p.id;
    let envoyer = Callback::new(move |_| {
        let m = motif.get_untracked();
        if modele::libelle_motif(&m) == "Motif inconnu" {
            erreur.set(Some(
                "Choisissez un motif : une annulation en a toujours un.".into(),
            ));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().cmpsv_annuler(id, &m).await?;
            Ok("Positionnement annulé. Il reste lisible dans l'historique.".to_string())
        });
    });
    view! {
        <section class="cmpsv-section cmpsv-annulation" aria-labelledby="cmpsv-annul">
            <h2 id="cmpsv-annul" class="vs-section-titre">{format!("Annuler le positionnement « {} »", p.element_libelle)}</h2>
            <p class="texte-attenue">"L'annulation ne supprime rien : le positionnement reste affiché, marqué annulé. Seuls son auteur et la direction peuvent l'annuler ; vous pourrez en saisir un nouveau ensuite."</p>
            <Selection id="cmpsv-motif" libelle="Motif" valeur=motif options=options_motifs() requis=true erreur=erreur/>
            <div class="cmpsv-actions">
                <Bouton variante=Variante::Danger desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>"Annuler ce positionnement"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| annulation_de.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn FormulairePositionner(
    eleve: Uuid,
    echelles: StoredValue<Vec<EchelleDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let referentiels = LocalResource::new(|| async { session::client().cmp_referentiels().await });
    view! {
        <section class="cmpsv-section" aria-labelledby="cmpsv-saisie">
            <h2 id="cmpsv-saisie" class="vs-section-titre">"Positionner l'élève"</h2>
            <p class="texte-attenue">"Le même jour, positionner de nouveau le même élément corrige votre positionnement : une nouvelle version est créée, l'ancienne est conservée."</p>
            {move || match referentiels.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des référentiels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiels.refetch())/> }.into_any(),
                Some(Ok(r)) => {
                    let en_vigueur: Vec<ReferentielDto> = r
                        .into_iter()
                        .filter(|x| x.versions.iter().any(|v| v.etat == "publiee"))
                        .collect();
                    if en_vigueur.is_empty() {
                        view! { <EtatVide titre="Aucun référentiel en vigueur" message="Aucune version publiée : demandez à la direction de publier un référentiel."/> }.into_any()
                    } else {
                        view! { <ChampsPositionner eleve=eleve referentiels=en_vigueur echelles=echelles ecriture=ecriture/> }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn ChampsPositionner(
    eleve: Uuid,
    referentiels: Vec<ReferentielDto>,
    echelles: StoredValue<Vec<EchelleDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let mut options_ref = vec![(String::new(), "Choisir un référentiel…".to_string())];
    options_ref.extend(
        referentiels
            .iter()
            .map(|r| (r.id.to_string(), format!("{} — {}", r.code, r.libelle))),
    );
    let referentiels = StoredValue::new(referentiels);
    let referentiel = RwSignal::new(String::new());
    let element = RwSignal::new(String::new());
    let statut = RwSignal::new(STATUT_POSITIONNE.to_string());
    let echelle = RwSignal::new(echelles.with_value(|e| {
        e.iter()
            .find(|x| x.code == "maitrise")
            .or(e.first())
            .map(|x| x.code.clone())
            .unwrap_or_default()
    }));
    let niveau = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let erreurs = RwSignal::new(ErreursPositionnement::default());
    // Échelle propre de l'élément choisi (CECRL, LSL, acquis : lot C7a) ; en cas d'erreur de lecture, l'échelle de la
    // classe reste proposée et le serveur tranche.
    let echelle_propre = LocalResource::new(move || {
        let choix = element.get();
        async move {
            match Uuid::parse_str(&choix) {
                Ok(e) => session::client()
                    .cmp_element_echelle(e)
                    .await
                    .ok()
                    .and_then(|x| x.echelle),
                Err(_) => None,
            }
        }
    });
    // La version en vigueur du référentiel choisi ; le détail est chargé seulement une fois le choix fait.
    let detail = LocalResource::new(move || {
        let choix = referentiel.get();
        async move {
            let version = Uuid::parse_str(&choix).ok().and_then(|rid| {
                referentiels.with_value(|rs| {
                    rs.iter().find(|r| r.id == rid).and_then(|r| {
                        r.versions
                            .iter()
                            .find(|v| v.etat == "publiee")
                            .map(|v| v.id)
                    })
                })
            });
            match version {
                Some(v) => session::client().cmp_version(v).await.map(Some),
                None => Ok::<Option<VersionDetailDto>, ApiError>(None),
            }
        }
    });
    let envoyer = Callback::new(move |_| {
        let r = verifier_positionnement(
            eleve,
            &element.get_untracked(),
            &statut.get_untracked(),
            &niveau.get_untracked(),
            // Un motif choisi puis un autre statut : il ne part pas avec la saisie.
            if statut.get_untracked() == STATUT_NON_EVALUABLE {
                motif.get_untracked()
            } else {
                String::new()
            }
            .as_str(),
            &date.get_untracked(),
            aujourdhui(),
        );
        match r {
            Err(e) => erreurs.set(*e),
            Ok(cmd) => {
                erreurs.set(Default::default());
                ecriture.lancer(async move {
                    let p = session::client().cmpsv_positionner(&cmd).await?;
                    Ok(if p.version > 1 {
                        format!("Positionnement corrigé (version {}).", p.version)
                    } else {
                        "Positionnement enregistré.".to_string()
                    })
                });
            }
        }
    });
    let err_element = Signal::derive(move || erreurs.get().element);
    let err_statut = Signal::derive(move || erreurs.get().statut);
    let err_niveau = Signal::derive(move || erreurs.get().niveau);
    let err_motif = Signal::derive(move || erreurs.get().motif);
    let err_date = Signal::derive(move || erreurs.get().date);
    view! {
        <Selection id="cmpsv-ref" libelle="Référentiel" valeur=referentiel options=options_ref/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des éléments…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(v))) => {
                let positionnables = elements_positionnables(&v);
                if positionnables.is_empty() {
                    view! { <Alerte niveau=Niveau::Avertissement titre="Cette version ne contient aucun élément à positionner (les blocs de regroupement et les éléments retirés ne se positionnent pas)."/> }.into_any()
                } else {
                    let opts = options_elements(&positionnables);
                    view! {
                        <Selection id="cmpsv-element" libelle="Élément" valeur=element options=opts requis=true erreur=err_element/>
                    }.into_any()
                }
            }
        }}
        <Selection id="cmpsv-statut" libelle="Statut" valeur=statut options=options_statuts() requis=true erreur=err_statut
            aide="« Absent » et « dispensé » viennent de l'évaluation : ils ne se saisissent pas ici."/>
        {move || (statut.get() == STATUT_POSITIONNE).then(|| {
            let propre = echelle_propre.get().flatten();
            let imposee = echelles.with_value(|e| echelle_imposee(e, propre.as_deref()).cloned());
            let aide = aide_echelle(imposee.as_ref());
            let choix_echelle = imposee.is_none().then(|| {
                let opts_echelles = echelles.with_value(|e| options_echelles(e));
                view! {
                    <Selection id="cmpsv-echelle" libelle="Échelle de la classe" valeur=echelle options=opts_echelles
                        aide="Celle que l'établissement a choisie pour le niveau de l'élève ; le serveur refuse un niveau d'une autre échelle."/>
                }
            });
            view! {
                {choix_echelle}
                {move || {
                    let opts = match imposee.clone() {
                        Some(e) => options_niveaux(&e),
                        None => echelles.with_value(|e| {
                            e.iter().find(|x| x.code == echelle.get()).map(options_niveaux).unwrap_or_default()
                        }),
                    };
                    niveau.set(String::new());
                    view! { <Selection id="cmpsv-niveau" libelle="Niveau" valeur=niveau options=opts requis=true erreur=err_niveau aide=aide.clone()/> }
                }}
            }
        })}
        {move || (statut.get() == STATUT_NON_EVALUABLE).then(|| view! {
            <Selection id="cmpsv-motif-ne" libelle="Motif interne" valeur=motif options=options_motifs_non_evaluable() requis=true erreur=err_motif
                aide="Visible de l'équipe seulement : ni la famille ni l'élève ne le voient."/>
        })}
        <ChampTexte id="cmpsv-date" libelle="Date (facultatif)" genre="date" valeur=date erreur=err_date
            aide="Vide : aujourd'hui. Jamais dans le futur."/>
        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>
            "Enregistrer le positionnement"
        </Bouton>
    }
}

// ───────────────────────────── Synthèses de période ─────────────────────────────

#[component]
fn SectionSyntheses(eleve: Uuid, echelles: StoredValue<Vec<EchelleDto>>) -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes().await });
    let matieres =
        LocalResource::new(|| async { session::client().matieres_structure(false).await });
    view! {
        <Alerte
            niveau=Niveau::Info
            titre="La synthèse d'une période est toujours posée par un professeur : la proposition calculée est une aide, jamais appliquée d'office."
        />
        {move || match (periodes.get(), matieres.get()) {
            (Some(Err(e)), _) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/> }.into_any(),
            (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| matieres.refetch())/> }.into_any(),
            (Some(Ok(p)), Some(Ok(m))) => view! { <ContenuSyntheses eleve=eleve periodes=p matieres=m echelles=echelles/> }.into_any(),
            _ => view! { <Squelette lignes=4 libelle="Chargement des périodes et des matières…"/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuSyntheses(
    eleve: Uuid,
    periodes: Vec<PeriodeNotesDto>,
    matieres: Vec<MatiereDto>,
    echelles: StoredValue<Vec<EchelleDto>>,
) -> impl IntoView {
    if periodes.is_empty() {
        return view! { <EtatVide titre="Aucune période" message="Aucune période de notes n'est définie pour l'année."/> }.into_any();
    }
    if matieres.is_empty() {
        return view! { <EtatVide titre="Aucune matière" message="Aucune matière n'est définie dans l'établissement."/> }.into_any();
    }
    let mut periodes = periodes;
    periodes.sort_by_key(|p| p.date_debut);
    // La période en cours, sinon la première.
    let jour = aujourdhui();
    let initiale = periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .unwrap_or(&periodes[0])
        .id;
    let options_periodes: Vec<(String, String)> = periodes
        .iter()
        .map(|p| {
            let fermee = if p.statut == "fermee" {
                " (fermée)"
            } else {
                ""
            };
            (p.id.to_string(), format!("{}{fermee}", p.libelle))
        })
        .collect();
    let mut options_matieres = vec![(String::new(), "Choisir une matière…".to_string())];
    options_matieres.extend(
        matieres
            .iter()
            .map(|m| (m.id.to_string(), m.libelle.clone())),
    );
    let periode = RwSignal::new(initiale.to_string());
    let matiere = RwSignal::new(String::new());
    let recharge = RwSignal::new(0u32);
    let noms: StoredValue<Vec<(Uuid, String)>> =
        StoredValue::new(matieres.iter().map(|m| (m.id, m.libelle.clone())).collect());
    let syntheses = LocalResource::new(move || {
        let _ = recharge.get();
        let p = periode.get();
        async move {
            match Uuid::parse_str(&p) {
                Ok(p) => session::client().cmpsv_syntheses(eleve, p).await,
                Err(_) => Ok(vec![]),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recharge.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Selection id="cmpsv-periode" libelle="Période" valeur=periode options=options_periodes/>
        <section class="cmpsv-section" aria-labelledby="cmpsv-syn-liste">
            <h2 id="cmpsv-syn-liste" class="vs-section-titre">"Synthèses de la période"</h2>
            {move || match syntheses.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des synthèses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| syntheses.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune synthèse" message="Aucune synthèse n'est encore posée pour cette période."/>
                }.into_any(),
                Some(Ok(l)) => view! { <TableauSyntheses l=l noms=noms echelles=echelles/> }.into_any(),
            }}
        </section>
        <FormulaireSynthese eleve=eleve periode=periode matiere=matiere options_matieres=options_matieres echelles=echelles ecriture=ecriture/>
    }.into_any()
}

#[component]
fn TableauSyntheses(
    l: Vec<SyntheseDto>,
    noms: StoredValue<Vec<(Uuid, String)>>,
    echelles: StoredValue<Vec<EchelleDto>>,
) -> impl IntoView {
    view! {
        <table class="ui-tableau cmpsv-tableau">
            <caption class="ui-sr">"Synthèses de la période : matière, état, version, dernière modification"</caption>
            <thead>
                <tr>
                    <th scope="col">"Matière"</th>
                    <th scope="col">"Synthèse"</th>
                    <th scope="col">"Version"</th>
                    <th scope="col">"Modifiée le"</th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|s| {
                    let nom = noms.with_value(|n| n.iter().find(|(i, _)| *i == s.matiere_id).map(|(_, l)| l.clone()))
                        .unwrap_or_else(|| "Matière non listée".to_string());
                    let phrase = echelles.with_value(|e| phrase_synthese(&s, e));
                    let ton = if s.different_de_la_proposition { TonEtat::Avertissement } else if s.statut == "valide" { TonEtat::Ok } else { TonEtat::Info };
                    view! {
                        <tr>
                            <th scope="row">{nom}</th>
                            <td><Badge libelle=phrase ton=ton/></td>
                            <td>{s.version}</td>
                            <td>{date_heure_paris(s.modifie_le)}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

#[component]
fn FormulaireSynthese(
    eleve: Uuid,
    periode: RwSignal<String>,
    matiere: RwSignal<String>,
    options_matieres: Vec<(String, String)>,
    echelles: StoredValue<Vec<EchelleDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let statut = RwSignal::new(STATUT_SYNTHESE_VALIDE.to_string());
    let niveau = RwSignal::new(String::new());
    let erreurs = RwSignal::new(ErreursSynthese::default());
    let proposition_demandee = RwSignal::new(0u32);
    let proposition = LocalResource::new(move || {
        let n = proposition_demandee.get();
        let (m, p) = (matiere.get(), periode.get());
        async move {
            // Rien n'est calculé tant que la personne ne le demande pas et que matière et période ne sont pas choisies.
            match (n, Uuid::parse_str(&m), Uuid::parse_str(&p)) {
                (0, _, _) | (_, Err(_), _) | (_, _, Err(_)) => Ok(None),
                (_, Ok(m), Ok(p)) => session::client()
                    .cmpsv_proposition(eleve, m, p)
                    .await
                    .map(Some),
            }
        }
    });
    let envoyer = Callback::new(move |_| {
        let r = verifier_synthese(
            eleve,
            &matiere.get_untracked(),
            &periode.get_untracked(),
            &statut.get_untracked(),
            &niveau.get_untracked(),
        );
        match r {
            Err(e) => erreurs.set(*e),
            Ok(cmd) => {
                erreurs.set(Default::default());
                ecriture.lancer(async move {
                    let s = session::client().cmpsv_valider_synthese(&cmd).await?;
                    Ok(if s.version > 1 {
                        format!("Synthèse corrigée (version {}).", s.version)
                    } else {
                        "Synthèse enregistrée.".to_string()
                    })
                });
            }
        }
    });
    let err_matiere = Signal::derive(move || erreurs.get().matiere);
    let err_niveau = Signal::derive(move || erreurs.get().niveau);
    let err_statut = Signal::derive(move || erreurs.get().statut);
    let demander = Callback::new(move |_| {
        if Uuid::parse_str(&matiere.get_untracked()).is_err() {
            erreurs.update(|e| e.matiere = Some("Choisissez la matière.".into()));
            return;
        }
        erreurs.update(|e| e.matiere = None);
        proposition_demandee.update(|v| *v += 1);
    });
    view! {
        <section class="cmpsv-section" aria-labelledby="cmpsv-syn-saisie">
            <h2 id="cmpsv-syn-saisie" class="vs-section-titre">"Poser la synthèse d'une matière"</h2>
            <Selection id="cmpsv-syn-matiere" libelle="Matière" valeur=matiere options=options_matieres requis=true erreur=err_matiere/>
            <Bouton variante=Variante::Secondaire on_click=demander>"Voir la proposition calculée"</Bouton>
            {move || match proposition.get() {
                None => view! { <Squelette lignes=2 libelle="Calcul de la proposition…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| proposition.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(p))) => {
                    let phrase = echelles.with_value(|e| phrase_proposition(&p, e));
                    let reprise = niveau_propose(&p);
                    view! {
                        <Alerte niveau=Niveau::Info titre=phrase/>
                        {reprise.map(|code| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                statut.set(STATUT_SYNTHESE_VALIDE.to_string());
                                niveau.set(code.clone());
                            })>"Reprendre ce niveau"</Bouton>
                        })}
                    }.into_any()
                }
            }}
            <Selection id="cmpsv-syn-statut" libelle="Synthèse" valeur=statut options=options_statuts_synthese() requis=true erreur=err_statut/>
            {move || (statut.get() == STATUT_SYNTHESE_VALIDE).then(|| {
                let opts = echelles.with_value(|e| echelle_synthese(e).map(options_niveaux).unwrap_or_default());
                view! { <Selection id="cmpsv-syn-niveau" libelle="Niveau de maîtrise" valeur=niveau options=opts requis=true erreur=err_niveau/> }
            })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=envoyer>
                "Enregistrer la synthèse"
            </Bouton>
            <p class="texte-attenue">"Une période fermée ne se modifie plus : la correction passe par la direction. Un écart avec la proposition est signalé, il ne bloque rien."</p>
        </section>
    }
}
