//! Gestion de l'offre d'enseignements (socle 5, lot S5) : `/web/referentiel/offre-gestion` (créer et modifier une
//! offre, associer des groupes, gérer les prérequis) et `/web/referentiel/regles-choix` (règles de choix et
//! incompatibilités d'une année). Routes `/structure/offres*`, `/structure/prerequis/{id}`, `/structure/regles-choix*`
//! et `/structure/incompatibilites*` d'`ent-api` : droits (`referentiel.gerer`), unicité des codes, cibles valides,
//! année non close et cohérence des règles sont décidés par le serveur ; `modele.rs` guide la saisie. Fermer ou
//! rouvrir une offre reste dans « Matières et offre d'enseignements ».

pub mod modele;

use ent_types::referentiel_admin::{AnneeStatutDto, MefDto, NiveauDto};
use ent_types::structure_groupes::GroupeDto;
use ent_types::structure_offre::{
    IncompatibiliteDto, MatiereDto, OffreDto, PrerequisDto, RegleChoixDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    composer_creation, composer_incompatibilite, composer_modification, composer_prerequis,
    composer_regle, est_archivee_incompatibilite, est_archivee_regle, libelle_admission,
    libelle_modalite, libelle_prerequis, options_offres, phrase_incompatibilite, phrase_regle,
    portee_regle, resume, ErreurChamp, FormOffre, ADMISSIONS, MODALITES, PUBLICS, TYPES_PREREQUIS,
};

pub const ADRESSE: &str = "/web/referentiel/offre-gestion";
pub const ADRESSE_REGLES: &str = "/web/referentiel/regles-choix";

type Liste<T> = LocalResource<Result<Vec<T>, ApiError>>;

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

fn fermer_apres_succes(ouvert: RwSignal<bool>, envoye: RwSignal<bool>, ecriture: Ecriture) {
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
}

fn options_annees(annees: &[AnneeStatutDto]) -> (String, Vec<(String, String)>) {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let options = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    (defaut, options)
}

fn options_fixes(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn options_niveaux(niveaux: &[NiveauDto]) -> Vec<(Uuid, String)> {
    let mut v: Vec<&NiveauDto> = niveaux.iter().filter(|n| n.actif).collect();
    v.sort_by(|a, b| a.ordre.cmp(&b.ordre).then_with(|| a.code.cmp(&b.code)));
    v.into_iter().map(|n| (n.id, n.libelle.clone())).collect()
}

fn libelle_mef(m: &MefDto) -> String {
    format!("{} — {}", m.code_mef, m.libelle_long)
}

fn options_mefs(mefs: &[MefDto]) -> Vec<(Uuid, String)> {
    let mut v: Vec<&MefDto> = mefs.iter().collect();
    v.sort_by(|a, b| a.code_mef.cmp(&b.code_mef));
    v.into_iter().map(|m| (m.id, libelle_mef(m))).collect()
}

/// Cases à cocher d'une liste de choix multiples (`<fieldset>` + `<legend>`).
#[component]
fn CasesMultiples(
    #[prop(into)] id: String,
    #[prop(into)] legende: String,
    options: Vec<(Uuid, String)>,
    choisis: RwSignal<Vec<Uuid>>,
    #[prop(optional, into)] aide: Option<String>,
) -> impl IntoView {
    view! {
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">{legende}</legend>
            {aide.map(|a| view! { <p class="texte-attenue">{a}</p> })}
            {if options.is_empty() {
                view! { <p class="texte-attenue">"Aucun choix disponible."</p> }.into_any()
            } else {
                options.into_iter().map(|(u, nom)| {
                    let cid = format!("{id}-{u}");
                    let pour = cid.clone();
                    view! {
                        <label class="ui-case" for=pour>
                            <input
                                id=cid
                                type="checkbox"
                                prop:checked=move || choisis.with(|c| c.contains(&u))
                                on:change=move |ev| {
                                    let coche = event_target_checked(&ev);
                                    choisis.update(|c| {
                                        c.retain(|x| *x != u);
                                        if coche {
                                            c.push(u);
                                        }
                                    });
                                }
                            />
                            <span>{nom}</span>
                        </label>
                    }
                }).collect_view().into_any()
            }}
        </fieldset>
    }
}

#[component]
fn ChoixAnnee(
    annees: LocalResource<Result<Vec<AnneeStatutDto>, ApiError>>,
    contenu: Callback<RwSignal<String>, AnyView>,
) -> impl IntoView {
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : l'offre se rattache à une année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let (defaut, options) = options_annees(&l);
                let annee = RwSignal::new(defaut);
                view! {
                    <div class="ra-formulaire mo-filtres">
                        <Selection id="og-annee" libelle="Année scolaire" valeur=annee options=options/>
                    </div>
                    {move || contenu.run(annee)}
                }.into_any()
            }
        }}
    }
}

// ───────────────────────── Offre : création, modification, groupes, prérequis ─────────────────────────

#[component]
pub fn PageOffreGestion() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Créer et gérer les enseignements"/>
        <EnTeteReferentiel
            titre="Créer et gérer les enseignements"
            sous_titre="Créer une offre, régler ses cibles et son admission, lui associer des groupes et déclarer ses prérequis."
            courant=ADRESSE
        />
        <ChoixAnnee annees=annees contenu=Callback::new(|annee| view! { <OffreAnnee annee=annee/> }.into_any())/>
    }
}

#[component]
fn OffreAnnee(annee: RwSignal<String>) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let offres: Liste<OffreDto> = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(id).await }
    });
    let niveaux: Liste<NiveauDto> =
        LocalResource::new(|| async { session::client().niveaux().await });
    let mefs: Liste<MefDto> = LocalResource::new(|| async { session::client().mefs().await });
    let matieres: Liste<MatiereDto> =
        LocalResource::new(|| async { session::client().matieres_structure(false).await });
    let groupes: Liste<GroupeDto> = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move { session::client().groupes_structure(id, "", false).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        offres.refetch();
        groupes.refetch();
    }));
    let (ouvert_offre, cible_offre) = (RwSignal::new(false), RwSignal::new(None::<OffreDto>));
    let (ouvert_liens, cible_liens) = (RwSignal::new(false), RwSignal::new(None::<Uuid>));
    let gerer = peut_gerer();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <ChampTexte id="og-recherche" libelle="Rechercher (code ou libellé)" valeur=texte genre="search"/>
            {move || gerer.get().then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| {
                    cible_offre.set(None);
                    ouvert_offre.set(true);
                })>"Nouvelle offre"</Bouton>
            })}
        </div>
        {move || match offres.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'offre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| offres.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune offre" message="Aucun enseignement n'est encore proposé pour cette année : créez la première offre."/>
            }.into_any(),
            Some(Ok(l)) => {
                let t = texte.get().trim().to_lowercase();
                let mut vues: Vec<OffreDto> = l
                    .into_iter()
                    .filter(|o| {
                        t.is_empty()
                            || o.code.to_lowercase().contains(&t)
                            || o.libelle.to_lowercase().contains(&t)
                    })
                    .collect();
                vues.sort_by(|a, b| a.ordre.cmp(&b.ordre).then_with(|| a.code.cmp(&b.code)));
                if vues.is_empty() {
                    view! { <EtatVide titre="Aucun résultat" message="Aucune offre ne correspond à cette recherche."/> }.into_any()
                } else {
                    view! {
                        <TableauGestion offres=vues cible_offre=cible_offre ouvert_offre=ouvert_offre
                            cible_liens=cible_liens ouvert_liens=ouvert_liens/>
                    }.into_any()
                }
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueOffre ouvert=ouvert_offre cible=cible_offre annee=annee niveaux=niveaux mefs=mefs
                matieres=matieres ecriture=ecriture/>
        })}
        <DialogueLiens ouvert=ouvert_liens cible=cible_liens offres=offres groupes=groupes matieres=matieres
            ecriture=ecriture/>
    }
}

#[component]
fn TableauGestion(
    offres: Vec<OffreDto>,
    cible_offre: RwSignal<Option<OffreDto>>,
    ouvert_offre: RwSignal<bool>,
    cible_liens: RwSignal<Option<Uuid>>,
    ouvert_liens: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Offre d'enseignements de l'année"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Code"</th>
                        <th scope="col">"Enseignement"</th>
                        <th scope="col">"Modalité"</th>
                        <th scope="col">"Groupes"</th>
                        <th scope="col">"Prérequis"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {offres.into_iter().map(|o| {
                        let fermee = o.ferme_le.is_some();
                        let id = o.id;
                        let nom = o.libelle.clone();
                        let pour_modifier = o.clone();
                        let etiquette_modifier = format!("Modifier l'offre {nom}");
                        let etiquette_liens = format!("Groupes et prérequis de l'offre {nom}");
                        view! {
                            <tr>
                                <th scope="row">{o.code.clone()}</th>
                                <td>
                                    {o.libelle.clone()}
                                    {fermee.then(|| view! { <Badge libelle="Fermée" ton=TonEtat::Avertissement/> })}
                                </td>
                                <td>{libelle_modalite(&o.modalite)}{format!(" — admission : {}", libelle_admission(&o.admission).to_lowercase())}</td>
                                <td>{o.groupe_ids.len()}</td>
                                <td>{o.prerequis.len()}</td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let (o, e1, e2) = (pour_modifier.clone(), etiquette_modifier.clone(), etiquette_liens.clone());
                                        view! {
                                            <Bouton variante=Variante::Secondaire libelle_accessible=e1
                                                on_click=Callback::new(move |_| { cible_offre.set(Some(o.clone())); ouvert_offre.set(true); })>"Modifier"</Bouton>
                                            <Bouton variante=Variante::Secondaire libelle_accessible=e2
                                                on_click=Callback::new(move |_| { cible_liens.set(Some(id)); ouvert_liens.set(true); })>"Groupes et prérequis"</Bouton>
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

/// Création (`cible` vide) ou modification d'une offre. Le code ne se modifie pas après la création.
#[component]
fn DialogueOffre(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<OffreDto>>,
    annee: RwSignal<String>,
    niveaux: Liste<NiveauDto>,
    mefs: Liste<MefDto>,
    matieres: Liste<MatiereDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (code, libelle, matiere) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (modalite, election, admission, public_type) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (capacite, date_limite, ordre) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (hors_contrat, ouvert_voeux) = (RwSignal::new(false), RwSignal::new(false));
    let (niveaux_sel, mefs_sel) = (
        RwSignal::new(Vec::<Uuid>::new()),
        RwSignal::new(Vec::<Uuid>::new()),
    );
    let filtre_mef = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if ouvert.get() {
            let f = cible
                .get_untracked()
                .map(|o| FormOffre::depuis(&o))
                .unwrap_or_else(FormOffre::nouveau);
            code.set(f.code);
            libelle.set(f.libelle);
            matiere.set(f.matiere);
            modalite.set(f.modalite);
            election.set(f.election);
            admission.set(f.admission);
            public_type.set(f.public_type);
            capacite.set(f.capacite);
            date_limite.set(f.date_limite);
            ordre.set(f.ordre);
            hors_contrat.set(f.hors_contrat);
            ouvert_voeux.set(f.ouvert_voeux);
            niveaux_sel.set(f.niveaux);
            mefs_sel.set(f.mefs);
            filtre_mef.set(String::new());
            erreurs.set(Vec::new());
            envoye.set(false);
            ecriture.erreur.set(None);
        }
    });
    let lire = move || FormOffre {
        code: code.get_untracked(),
        libelle: libelle.get_untracked(),
        matiere: matiere.get_untracked(),
        modalite: modalite.get_untracked(),
        election: election.get_untracked(),
        admission: admission.get_untracked(),
        public_type: public_type.get_untracked(),
        capacite: capacite.get_untracked(),
        date_limite: date_limite.get_untracked(),
        ordre: ordre.get_untracked(),
        hors_contrat: hors_contrat.get_untracked(),
        ouvert_voeux: ouvert_voeux.get_untracked(),
        niveaux: niveaux_sel.get_untracked(),
        mefs: mefs_sel.get_untracked(),
    };
    let enregistrer = move |_| {
        let f = lire();
        match cible.get_untracked() {
            None => match annee.get_untracked().parse::<Uuid>() {
                Err(_) => erreurs.set(vec![("of-code", "Choisissez une année.".to_string())]),
                Ok(a) => match composer_creation(a, &f) {
                    Err(e) => erreurs.set(e),
                    Ok(corps) => {
                        erreurs.set(Vec::new());
                        envoye.set(true);
                        ecriture.lancer(async move {
                            session::client().creer_offre_structure(&corps).await?;
                            Ok("Offre créée.".to_string())
                        });
                    }
                },
            },
            Some(o) => match composer_modification(&o, &f) {
                Err(e) => erreurs.set(e),
                Ok(None) => ouvert.set(false),
                Ok(Some(m)) => {
                    erreurs.set(Vec::new());
                    envoye.set(true);
                    let id = o.id;
                    ecriture.lancer(async move {
                        session::client().modifier_offre_structure(id, &m).await?;
                        Ok("Offre modifiée.".to_string())
                    });
                }
            },
        }
    };
    let creation = Signal::derive(move || cible.with(Option::is_none));
    let options_matieres = move || {
        let mut o = vec![(String::new(), "— aucune —".to_string())];
        if let Some(Ok(l)) = matieres.get() {
            let mut l = l;
            l.sort_by(|a, b| a.libelle.cmp(&b.libelle));
            o.extend(l.into_iter().map(|m| (m.id.to_string(), m.libelle)));
        }
        o
    };
    view! {
        <Dialogue ouvert=ouvert titre="Offre d'enseignement" id="dlg-offre-gestion">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="of-code" libelle="Code" valeur=code requis=true erreur=erreur_de(erreurs, "of-code")
                    desactive=Signal::derive(move || !creation.get())
                    aide="Lettres, chiffres, tiret, souligné et point (40 caractères). Le code ne change plus après la création."/>
                <ChampTexte id="of-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "of-libelle")/>
                {move || view! {
                    <Selection id="of-matiere" libelle="Matière (facultative)" valeur=matiere options=options_matieres()
                        erreur=erreur_de(erreurs, "of-matiere")/>
                }}
                <Selection id="of-modalite" libelle="Modalité" valeur=modalite options=options_fixes(&MODALITES) requis=true
                    erreur=erreur_de(erreurs, "of-modalite")/>
                <ChampTexte id="of-election" libelle="Code d'élection (facultatif)" valeur=election erreur=erreur_de(erreurs, "of-election")
                    aide="Code de la modalité d'élection (lettres et chiffres, 10 caractères au plus)."/>
                <Selection id="of-admission" libelle="Admission" valeur=admission options=options_fixes(&ADMISSIONS) requis=true
                    erreur=erreur_de(erreurs, "of-admission")/>
                <Selection id="of-public" libelle="Public" valeur=public_type options=options_fixes(&PUBLICS) requis=true
                    erreur=erreur_de(erreurs, "of-public")/>
                <ChampTexte id="of-capacite" libelle="Capacité (facultative)" valeur=capacite genre="number" inputmode="numeric"
                    erreur=erreur_de(erreurs, "of-capacite") aide="Laissez vide pour ne pas limiter les effectifs."/>
                <ChampTexte id="of-date-limite" libelle="Date limite de choix (facultative)" valeur=date_limite genre="date"
                    erreur=erreur_de(erreurs, "of-date-limite")/>
                <ChampTexte id="of-ordre" libelle="Ordre d'affichage" valeur=ordre genre="number" inputmode="numeric"
                    erreur=erreur_de(erreurs, "of-ordre")/>
                <Case id="of-hors-contrat" libelle="Enseignement hors contrat" coche=hors_contrat/>
                <Case id="of-voeux" libelle="Ouvert aux vœux des familles" coche=ouvert_voeux/>
                {move || {
                    let l = niveaux.get().and_then(|r| r.ok()).unwrap_or_default();
                    view! {
                        <CasesMultiples id="of-niveau" legende="Niveaux concernés" options=options_niveaux(&l) choisis=niveaux_sel
                            aide="Sans niveau ni MEF, l'offre n'est proposée à personne en particulier."/>
                    }
                }}
                <ChampTexte id="of-mef-filtre" libelle="Filtrer les MEF" valeur=filtre_mef genre="search"/>
                {move || {
                    let l = mefs.get().and_then(|r| r.ok()).unwrap_or_default();
                    let t = filtre_mef.get().trim().to_lowercase();
                    let choisis = mefs_sel.get_untracked();
                    let options: Vec<(Uuid, String)> = options_mefs(&l)
                        .into_iter()
                        .filter(|(id, nom)| choisis.contains(id) || t.is_empty() || nom.to_lowercase().contains(&t))
                        .take(60)
                        .collect();
                    view! { <CasesMultiples id="of-mef" legende="MEF concernés" options=options choisis=mefs_sel/> }
                }}
                {move || (!erreurs.with(|e| e.is_empty())).then(|| view! {
                    <Alerte niveau=Niveau::Erreur titre="Corrigez les champs signalés.".to_string()/>
                })}
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Action en attente de confirmation dans la fenêtre « Groupes et prérequis ».
#[derive(Clone, Debug, PartialEq, Eq)]
enum ActionLien {
    Dissocier {
        offre: Uuid,
        groupe: Uuid,
        nom: String,
    },
    Retirer {
        prerequis: Uuid,
        nom: String,
    },
}

impl ActionLien {
    fn message(&self) -> String {
        match self {
            Self::Dissocier { nom, .. } => format!(
                "Dissocier le groupe « {nom} » de cette offre ? Les enseignements déjà suivis ne sont pas supprimés ; le contrôle des enseignements signalera les écarts éventuels."
            ),
            Self::Retirer { nom, .. } => format!("Retirer le prérequis « {nom} » de cette offre ?"),
        }
    }
}

#[component]
fn DialogueLiens(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<Uuid>>,
    offres: Liste<OffreDto>,
    groupes: Liste<GroupeDto>,
    matieres: Liste<MatiereDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let groupe = RwSignal::new(String::new());
    let (type_p, offre_p, matiere_p) = (
        RwSignal::new("offre_meme_annee".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let bloquant = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let action = RwSignal::new(None::<ActionLien>);
    let confirmation = RwSignal::new(false);
    Effect::new(move |_| {
        if !ouvert.get() {
            groupe.set(String::new());
            offre_p.set(String::new());
            matiere_p.set(String::new());
            bloquant.set(false);
            erreurs.set(Vec::new());
            ecriture.erreur.set(None);
        }
    });
    let toutes = move || offres.get().and_then(|r| r.ok()).unwrap_or_default();
    let offre = move || {
        let id = cible.get()?;
        toutes().into_iter().find(|o| o.id == id)
    };
    let associer = move |_| {
        let (Some(o), Ok(g)) = (
            cible.get_untracked(),
            groupe.get_untracked().parse::<Uuid>(),
        ) else {
            erreurs.set(vec![("lg-groupe", "Choisissez un groupe.".to_string())]);
            return;
        };
        erreurs.set(Vec::new());
        groupe.set(String::new());
        ecriture.lancer(async move {
            session::client().associer_groupe_offre(o, g).await?;
            Ok("Groupe associé.".to_string())
        });
    };
    let ajouter = move |_| {
        let Some(o) = cible.get_untracked() else {
            return;
        };
        match composer_prerequis(
            o,
            &type_p.get_untracked(),
            &offre_p.get_untracked(),
            &matiere_p.get_untracked(),
            bloquant.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                offre_p.set(String::new());
                matiere_p.set(String::new());
                ecriture.lancer(async move {
                    session::client().ajouter_prerequis_offre(o, &corps).await?;
                    Ok("Prérequis ajouté.".to_string())
                });
            }
        }
    };
    let confirmer = Callback::new(move |_| {
        let Some(a) = action.get_untracked() else {
            return;
        };
        match a {
            ActionLien::Dissocier { offre, groupe, .. } => ecriture.lancer(async move {
                session::client()
                    .dissocier_groupe_offre(offre, groupe)
                    .await?;
                Ok("Groupe dissocié.".to_string())
            }),
            ActionLien::Retirer { prerequis, .. } => ecriture.lancer(async move {
                session::client().retirer_prerequis_offre(prerequis).await?;
                Ok("Prérequis retiré.".to_string())
            }),
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Groupes et prérequis" id="dlg-offre-liens">
            {move || match offre() {
                None => view! { <p class="texte-attenue">"Offre introuvable."</p> }.into_any(),
                Some(o) => {
                    let ferme = o.ferme_le.is_some();
                    let tous_groupes = groupes.get().and_then(|r| r.ok()).unwrap_or_default();
                    let lies: Vec<(Uuid, String)> = o.groupe_ids.iter().map(|g| {
                        let nom = tous_groupes
                            .iter()
                            .find(|x| x.id == *g)
                            .map(|x| format!("{} — {}", x.code, x.libelle))
                            .unwrap_or_else(|| "Groupe inconnu".to_string());
                        (*g, nom)
                    }).collect();
                    let libres: Vec<(String, String)> = std::iter::once((String::new(), "— choisir —".to_string()))
                        .chain(tous_groupes.iter()
                            .filter(|g| g.offre_id.is_none() && g.ferme_le.is_none())
                            .map(|g| (g.id.to_string(), format!("{} — {}", g.code, g.libelle))))
                        .collect();
                    let matieres_l = matieres.get().and_then(|r| r.ok()).unwrap_or_default();
                    let autres = toutes();
                    let prerequis: Vec<(PrerequisDto, String)> = o.prerequis.iter()
                        .map(|p| (p.clone(), libelle_prerequis(p, &autres, &matieres_l)))
                        .collect();
                    let options_o = options_offres(&autres, "— choisir —", Some(o.id));
                    let options_m: Vec<(String, String)> = std::iter::once((String::new(), "— choisir —".to_string()))
                        .chain(matieres_l.iter().map(|m| (m.id.to_string(), m.libelle.clone())))
                        .collect();
                    let id_offre = o.id;
                    view! {
                        <h3 class="vs-section-titre">{format!("{} — {}", o.code, o.libelle)}</h3>
                        {ferme.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Cette offre est fermée : ses groupes et prérequis ne se modifient plus.".to_string()/> })}
                        <section aria-labelledby="lg-groupes">
                            <h4 id="lg-groupes">"Groupes associés"</h4>
                            {if lies.is_empty() {
                                view! { <p class="texte-attenue">"Aucun groupe n'est associé à cette offre."</p> }.into_any()
                            } else {
                                view! {
                                    <ul class="ra-liste">
                                        {lies.into_iter().map(|(g, nom)| {
                                            let etiquette = format!("Dissocier le groupe {nom}");
                                            let a = ActionLien::Dissocier { offre: id_offre, groupe: g, nom: nom.clone() };
                                            view! {
                                                <li>
                                                    {nom}
                                                    <Bouton variante=Variante::Discret libelle_accessible=etiquette desactive=ferme
                                                        on_click=Callback::new(move |_| { action.set(Some(a.clone())); confirmation.set(true); })>"Dissocier"</Bouton>
                                                </li>
                                            }
                                        }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                            <Selection id="lg-groupe" libelle="Associer un groupe" valeur=groupe options=libres desactive=ferme
                                erreur=erreur_de(erreurs, "lg-groupe") aide="Seuls les groupes ouverts et sans offre sont proposés."/>
                            <Bouton variante=Variante::Secondaire desactive=ferme en_cours=ecriture.en_cours on_click=Callback::new(associer)>"Associer"</Bouton>
                        </section>
                        <section aria-labelledby="lg-prerequis">
                            <h4 id="lg-prerequis">"Prérequis"</h4>
                            {if prerequis.is_empty() {
                                view! { <p class="texte-attenue">"Aucun prérequis : l'enseignement est accessible à tous les élèves ciblés."</p> }.into_any()
                            } else {
                                view! {
                                    <ul class="ra-liste">
                                        {prerequis.into_iter().map(|(p, nom)| {
                                            let etiquette = format!("Retirer le prérequis {nom}");
                                            let a = ActionLien::Retirer { prerequis: p.id, nom: nom.clone() };
                                            view! {
                                                <li>
                                                    {nom}
                                                    {if p.bloquant {
                                                        view! { <Badge libelle="Bloquant" ton=TonEtat::Mal/> }.into_any()
                                                    } else {
                                                        view! { <Badge libelle="Avertissement" ton=TonEtat::Avertissement/> }.into_any()
                                                    }}
                                                    <Bouton variante=Variante::Discret libelle_accessible=etiquette desactive=ferme
                                                        on_click=Callback::new(move |_| { action.set(Some(a.clone())); confirmation.set(true); })>"Retirer"</Bouton>
                                                </li>
                                            }
                                        }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                            <Selection id="pr-type" libelle="Type de prérequis" valeur=type_p options=options_fixes(&TYPES_PREREQUIS) desactive=ferme/>
                            {move || if type_p.get() == "offre_meme_annee" {
                                view! {
                                    <Selection id="pr-offre" libelle="Enseignement requis" valeur=offre_p options=options_o.clone() desactive=ferme
                                        erreur=erreur_de(erreurs, "pr-offre")/>
                                }.into_any()
                            } else {
                                view! {
                                    <Selection id="pr-matiere" libelle="Matière requise" valeur=matiere_p options=options_m.clone() desactive=ferme
                                        erreur=erreur_de(erreurs, "pr-matiere")/>
                                }.into_any()
                            }}
                            <Case id="pr-bloquant" libelle="Prérequis bloquant (sinon simple avertissement)" coche=bloquant desactive=ferme/>
                            <Bouton variante=Variante::Secondaire desactive=ferme en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Ajouter le prérequis"</Bouton>
                        </section>
                    }.into_any()
                }
            }}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Fermer"</Bouton>
            </div>
        </Dialogue>
        {move || view! {
            <Confirmation ouvert=confirmation id="dlg-offre-liens-confirmation" titre="Confirmer"
                message=action.get().map(|a| a.message()).unwrap_or_default()
                libelle_confirmer="Confirmer" danger=true on_confirmer=confirmer/>
        }}
    }
}

// ───────────────────────── Règles de choix et incompatibilités ─────────────────────────

#[component]
pub fn PageReglesChoix() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Règles de choix et incompatibilités"/>
        <EnTeteReferentiel
            titre="Règles de choix et incompatibilités"
            sous_titre="Combien d'enseignements parmi quelles offres, et quels enseignements ne se suivent pas ensemble."
            courant=ADRESSE_REGLES
        />
        <ChoixAnnee annees=annees contenu=Callback::new(|annee| view! { <ReglesAnnee annee=annee/> }.into_any())/>
    }
}

#[component]
fn ReglesAnnee(annee: RwSignal<String>) -> impl IntoView {
    let offres: Liste<OffreDto> = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(id).await }
    });
    let regles: Liste<RegleChoixDto> = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>();
        async move {
            match id {
                Ok(id) => session::client().regles_choix_structure(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let incompat: Liste<IncompatibiliteDto> = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>();
        async move {
            match id {
                Ok(id) => session::client().incompatibilites_structure(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let niveaux: Liste<NiveauDto> =
        LocalResource::new(|| async { session::client().niveaux().await });
    let mefs: Liste<MefDto> = LocalResource::new(|| async { session::client().mefs().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        regles.refetch();
        incompat.refetch();
    }));
    let gerer = peut_gerer();
    let (ouvert_regle, ouvert_incompat) = (RwSignal::new(false), RwSignal::new(false));
    let action = RwSignal::new(None::<(bool, Uuid, String)>);
    let confirmation = RwSignal::new(false);
    let confirmer = Callback::new(move |_| {
        let Some((regle, id, _)) = action.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            if regle {
                session::client().archiver_regle_choix_structure(id).await?;
                Ok("Règle archivée.".to_string())
            } else {
                session::client()
                    .archiver_incompatibilite_structure(id)
                    .await?;
                Ok("Incompatibilité archivée.".to_string())
            }
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="ra-section" aria-labelledby="rc-regles">
            <h2 id="rc-regles" class="vs-section-titre">"Règles de choix"</h2>
            {move || gerer.get().then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert_regle.set(true))>"Nouvelle règle"</Bouton>
            })}
            {move || match (regles.get(), offres.get()) {
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { regles.refetch(); offres.refetch(); })/>
                }.into_any(),
                (Some(Ok(l)), Some(Ok(o))) => {
                    let actives: Vec<RegleChoixDto> = l.into_iter().filter(|r| !est_archivee_regle(r)).collect();
                    if actives.is_empty() {
                        view! { <EtatVide titre="Aucune règle" message="Aucune règle de choix n'est définie pour cette année : les élèves peuvent suivre n'importe quelle combinaison."/> }.into_any()
                    } else {
                        let ns = niveaux.get().and_then(|r| r.ok()).unwrap_or_default();
                        let ms = mefs.get().and_then(|r| r.ok()).unwrap_or_default();
                        view! {
                            <p class="texte-attenue">{resume(actives.len(), "règle", "règles")}</p>
                            <ul class="ra-liste">
                                {actives.into_iter().map(|r| {
                                    let niveau = r.niveau_id.and_then(|id| ns.iter().find(|n| n.id == id)).map(|n| n.libelle.clone());
                                    let mef = r.mef_id.and_then(|id| ms.iter().find(|m| m.id == id)).map(libelle_mef);
                                    let portee = portee_regle(&r, niveau.as_deref(), mef.as_deref());
                                    let phrase = phrase_regle(&r, &o);
                                    let nom = r.libelle.clone();
                                    let etiquette = format!("Archiver la règle {nom}");
                                    let (id, nom_a) = (r.id, nom);
                                    view! {
                                        <li>
                                            <strong>{phrase}</strong>
                                            <span class="texte-attenue">{format!(" — {portee}")}</span>
                                            {move || gerer.get().then(|| {
                                                let (etiquette, nom_a) = (etiquette.clone(), nom_a.clone());
                                                view! {
                                                    <Bouton variante=Variante::Discret libelle_accessible=etiquette
                                                        on_click=Callback::new(move |_| { action.set(Some((true, id, nom_a.clone()))); confirmation.set(true); })>"Archiver"</Bouton>
                                                }
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
                _ => view! { <Squelette lignes=3 libelle="Chargement des règles…"/> }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="rc-incompat">
            <h2 id="rc-incompat" class="vs-section-titre">"Incompatibilités"</h2>
            {move || gerer.get().then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert_incompat.set(true))>"Nouvelle incompatibilité"</Bouton>
            })}
            {move || match (incompat.get(), offres.get()) {
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { incompat.refetch(); offres.refetch(); })/>
                }.into_any(),
                (Some(Ok(l)), Some(Ok(o))) => {
                    let actives: Vec<IncompatibiliteDto> = l.into_iter().filter(|i| !est_archivee_incompatibilite(i)).collect();
                    if actives.is_empty() {
                        view! { <EtatVide titre="Aucune incompatibilité" message="Aucun couple d'enseignements n'est déclaré incompatible pour cette année."/> }.into_any()
                    } else {
                        view! {
                            <p class="texte-attenue">{resume(actives.len(), "incompatibilité", "incompatibilités")}</p>
                            <ul class="ra-liste">
                                {actives.into_iter().map(|i| {
                                    let phrase = phrase_incompatibilite(&i, &o);
                                    let id = i.id;
                                    let nom_a = phrase.clone();
                                    view! {
                                        <li>
                                            {phrase}
                                            {move || gerer.get().then(|| {
                                                let nom_a = nom_a.clone();
                                                view! {
                                                    <Bouton variante=Variante::Discret libelle_accessible="Archiver cette incompatibilité"
                                                        on_click=Callback::new(move |_| { action.set(Some((false, id, nom_a.clone()))); confirmation.set(true); })>"Archiver"</Bouton>
                                                }
                                            })}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
                _ => view! { <Squelette lignes=3 libelle="Chargement des incompatibilités…"/> }.into_any(),
            }}
        </section>
        {move || gerer.get().then(|| view! {
            <DialogueRegle ouvert=ouvert_regle annee=annee offres=offres niveaux=niveaux mefs=mefs ecriture=ecriture/>
            <DialogueIncompatibilite ouvert=ouvert_incompat offres=offres ecriture=ecriture/>
        })}
        {move || view! {
            <Confirmation ouvert=confirmation id="dlg-regles-archivage" titre="Archiver"
                message=action.get().map(|(r, _, n)| {
                    let quoi = if r { "la règle" } else { "l'incompatibilité" };
                    format!("Archiver {quoi} « {n} » ? Elle ne sera plus appliquée aux nouveaux choix ; l'historique est conservé.")
                }).unwrap_or_default()
                libelle_confirmer="Archiver" danger=true on_confirmer=confirmer/>
        }}
    }
}

#[component]
fn DialogueRegle(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    offres: Liste<OffreDto>,
    niveaux: Liste<NiveauDto>,
    mefs: Liste<MefDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (niveau, mef, libelle, min, max) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("1".to_string()),
        RwSignal::new(String::new()),
    );
    let bloquant = RwSignal::new(true);
    let choisies = RwSignal::new(Vec::<Uuid>::new());
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if ouvert.get() {
            niveau.set(String::new());
            mef.set(String::new());
            libelle.set(String::new());
            min.set("1".to_string());
            max.set(String::new());
            bloquant.set(true);
            choisies.set(Vec::new());
            erreurs.set(Vec::new());
            envoye.set(false);
            ecriture.erreur.set(None);
        }
    });
    let enregistrer = move |_| {
        let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
            erreurs.set(vec![("rc-libelle", "Choisissez une année.".to_string())]);
            return;
        };
        match composer_regle(
            a,
            &niveau.get_untracked(),
            &mef.get_untracked(),
            &libelle.get_untracked(),
            &choisies.get_untracked(),
            &min.get_untracked(),
            &max.get_untracked(),
            bloquant.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .creer_regle_choix_structure(&corps)
                        .await?;
                    Ok("Règle créée.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Nouvelle règle de choix" id="dlg-regle-choix">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="rc-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "rc-libelle")
                    placeholder="Langue vivante 2"/>
                {move || {
                    let ns = niveaux.get().and_then(|r| r.ok()).unwrap_or_default();
                    let mut o = vec![(String::new(), "— tous —".to_string())];
                    o.extend(options_niveaux(&ns).into_iter().map(|(i, n)| (i.to_string(), n)));
                    view! {
                        <Selection id="rc-niveau" libelle="Niveau concerné" valeur=niveau options=o erreur=erreur_de(erreurs, "rc-niveau")
                            aide="Niveau ou MEF, pas les deux ; sans l'un ni l'autre, la règle vaut pour toute l'année."/>
                    }
                }}
                {move || {
                    let ms = mefs.get().and_then(|r| r.ok()).unwrap_or_default();
                    let mut o = vec![(String::new(), "— aucun —".to_string())];
                    o.extend(options_mefs(&ms).into_iter().map(|(i, n)| (i.to_string(), n)));
                    view! { <Selection id="rc-mef" libelle="MEF concerné" valeur=mef options=o erreur=erreur_de(erreurs, "rc-mef")/> }
                }}
                {move || {
                    let o = offres.get().and_then(|r| r.ok()).unwrap_or_default();
                    let options: Vec<(Uuid, String)> = options_offres(&o, "", None)
                        .into_iter()
                        .filter_map(|(id, nom)| id.parse::<Uuid>().ok().map(|u| (u, nom)))
                        .collect();
                    view! {
                        <CasesMultiples id="rc-offre" legende="Parmi ces enseignements" options=options choisis=choisies
                            aide="De 1 à 50 enseignements ; les offres fermées ne sont pas proposées."/>
                    }
                }}
                {move || erreur_de(erreurs, "rc-offres").get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ChampTexte id="rc-min" libelle="Minimum" valeur=min genre="number" inputmode="numeric" erreur=erreur_de(erreurs, "rc-min")/>
                <ChampTexte id="rc-max" libelle="Maximum (facultatif)" valeur=max genre="number" inputmode="numeric" erreur=erreur_de(erreurs, "rc-max")
                    aide="Laissez vide pour ne pas plafonner."/>
                <Case id="rc-bloquant" libelle="Règle bloquante (sinon simple avertissement)" coche=bloquant/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Créer la règle"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueIncompatibilite(
    ouvert: RwSignal<bool>,
    offres: Liste<OffreDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (a, b, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let bloquant = RwSignal::new(true);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if ouvert.get() {
            a.set(String::new());
            b.set(String::new());
            motif.set(String::new());
            bloquant.set(true);
            erreurs.set(Vec::new());
            envoye.set(false);
            ecriture.erreur.set(None);
        }
    });
    let enregistrer = move |_| match composer_incompatibilite(
        &a.get_untracked(),
        &b.get_untracked(),
        &motif.get_untracked(),
        bloquant.get_untracked(),
    ) {
        Err(e) => erreurs.set(e),
        Ok(corps) => {
            erreurs.set(Vec::new());
            envoye.set(true);
            ecriture.lancer(async move {
                session::client()
                    .declarer_incompatibilite_structure(&corps)
                    .await?;
                Ok("Incompatibilité déclarée.".to_string())
            });
        }
    };
    let options = move || {
        options_offres(
            &offres.get().and_then(|r| r.ok()).unwrap_or_default(),
            "— choisir —",
            None,
        )
    };
    view! {
        <Dialogue ouvert=ouvert titre="Nouvelle incompatibilité" id="dlg-incompatibilite">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                {move || view! {
                    <Selection id="ic-a" libelle="Premier enseignement" valeur=a options=options() requis=true erreur=erreur_de(erreurs, "ic-a")/>
                    <Selection id="ic-b" libelle="Second enseignement" valeur=b options=options() requis=true erreur=erreur_de(erreurs, "ic-b")/>
                }}
                <ZoneTexte id="ic-motif" libelle="Motif (facultatif)" valeur=motif erreur=erreur_de(erreurs, "ic-motif")/>
                <Case id="ic-bloquant" libelle="Incompatibilité bloquante (sinon simple avertissement)" coche=bloquant/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Déclarer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
