//! Grilles horaires versionnées (socle 5, lot S7) : `/web/referentiel/grilles`. Versions d'une grille (créneaux,
//! coupure matin / après-midi, cibles site, niveau, jours), nouvelle version à une date d'effet, remplacement ou
//! suppression d'une version qui n'a pas commencé, coupure à partir d'une date. Routes `/structure/grilles*` d'`ent-api` :
//! droits, gel d'une version commencée et réservation de la coupure à la direction et à l'administrateur sont jugés par
//! le serveur. La date du jour vient du navigateur : elle ne sert qu'à refuser tôt une date d'effet passée.

pub mod modele;

use ent_types::referentiel_admin::{NiveauDto, SiteDto};
use ent_types::structure_periodes::{CibleGrilleDto, CoupureGrilleDto, GrilleStructureDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, EtatVide, Niveau, Selection,
    Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    composer_cible, composer_remplacement, composer_version, etat_version, grouper_versions,
    heure_courte, libelle_jours, libelle_nature, libelle_validite, lignes_de, lire_heure,
    modifiable, resume_grilles, ErreurChamp, LigneCreneau, JOURS, NATURES,
};

pub const ADRESSE: &str = "/web/referentiel/grilles";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

/// La coupure des demi-journées est réservée à la direction et à l'administrateur (le serveur le vérifie).
fn peut_couper() -> Signal<bool> {
    let gerer = peut_gerer();
    let droits = use_droits();
    Signal::derive(move || gerer.get() && droits.get().gerer_roles)
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

/// Ce que la boîte d'édition fait : une nouvelle grille (`None`), une nouvelle version d'une grille existante
/// (préremplie depuis une version) ou le remplacement d'une version qui n'a pas commencé.
#[derive(Clone, Debug, PartialEq)]
pub enum ModeEdition {
    Nouvelle,
    NouvelleVersion(GrilleStructureDto),
    Remplacer(GrilleStructureDto),
}

#[component]
pub fn PageGrilles() -> impl IntoView {
    let grilles = LocalResource::new(|| async { session::client().grilles_structure().await });
    let sites = LocalResource::new(|| async { session::client().sites().await });
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| grilles.refetch()));
    let mode = RwSignal::new(None::<ModeEdition>);
    let edition = RwSignal::new(false);
    let cible_coupure = RwSignal::new(None::<GrilleStructureDto>);
    let coupure = RwSignal::new(false);
    let cible_suppression = RwSignal::new(None::<GrilleStructureDto>);
    let suppression = RwSignal::new(false);
    let gerer = peut_gerer();
    let couper = peut_couper();
    let lister_sites = move || -> Vec<SiteDto> {
        sites
            .get()
            .and_then(|r| r.ok())
            .map(|v| v.into_iter().filter(|s| s.actif).collect())
            .unwrap_or_default()
    };
    let lister_niveaux = move || -> Vec<NiveauDto> {
        niveaux
            .get()
            .and_then(|r| r.ok())
            .map(|v| v.into_iter().filter(|n| n.actif).collect())
            .unwrap_or_default()
    };
    view! {
        <Title text="Grilles horaires"/>
        <EnTeteReferentiel
            titre="Grilles horaires"
            sous_titre="Créneaux, coupure matin / après-midi et versions datées de la grille de l'établissement."
            courant=ADRESSE
        />
        <RetourEcriture ecriture=ecriture/>
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire
                    on_click=Callback::new(move |_| { mode.set(Some(ModeEdition::Nouvelle)); edition.set(true); })>
                    "Créer une grille"
                </Bouton>
            </div>
        })}
        {move || match grilles.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des grilles…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| grilles.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune grille" message="Aucune grille horaire n'est définie."/>
            }.into_any(),
            Some(Ok(l)) => {
                let groupes = grouper_versions(&l);
                let resume = resume_grilles(groupes.len());
                let (sv, nv) = (lister_sites(), lister_niveaux());
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    {groupes.into_iter().map(|(code, versions)| view! {
                        <CarteGrille code=code versions=versions sites=sv.clone() niveaux=nv.clone()
                            mode=mode edition=edition coupure_cible=cible_coupure coupure=coupure
                            suppression_cible=cible_suppression suppression=suppression/>
                    }).collect_view()}
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueGrille ouvert=edition mode=mode sites=Signal::derive(lister_sites)
                niveaux=Signal::derive(lister_niveaux) ecriture=ecriture/>
            <Confirmation ouvert=suppression id="dlg-grille-supprimer" titre="Supprimer cette version"
                message="Cette version de la grille n'a pas commencé : elle sera supprimée. La version précédente reprend alors sa durée."
                libelle_confirmer="Supprimer" danger=true
                on_confirmer=Callback::new(move |_| {
                    if let Some(g) = cible_suppression.get_untracked() {
                        ecriture.lancer(async move {
                            session::client().supprimer_grille_structure(g.id).await?;
                            Ok("Version supprimée.".to_string())
                        });
                    }
                })/>
        })}
        {move || couper.get().then(|| view! {
            <DialogueCoupure ouvert=coupure cible=cible_coupure ecriture=ecriture/>
        })}
    }
}

#[component]
#[allow(clippy::too_many_arguments)]
fn CarteGrille(
    code: String,
    versions: Vec<GrilleStructureDto>,
    sites: Vec<SiteDto>,
    niveaux: Vec<NiveauDto>,
    mode: RwSignal<Option<ModeEdition>>,
    edition: RwSignal<bool>,
    coupure_cible: RwSignal<Option<GrilleStructureDto>>,
    coupure: RwSignal<bool>,
    suppression_cible: RwSignal<Option<GrilleStructureDto>>,
    suppression: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    let couper = peut_couper();
    let aujourd_hui = aujourdhui();
    let titre = format!("Grille {code}");
    let aria = titre.clone();
    let derniere = versions.first().cloned();
    let (a_modele, a_coupure) = (derniere.clone(), derniere);
    view! {
        <section class="ra-carte" aria-label=aria>
            <h2>{titre}</h2>
            {move || gerer.get().then(|| {
                let m = a_modele.clone();
                let a_coupure = a_coupure.clone();
                m.map(|g| {
                    let e = format!("Créer une nouvelle version de la grille {}", g.code);
                    view! {
                        <div class="ra-actions">
                            <Bouton variante=Variante::Secondaire libelle_accessible=e
                                on_click=Callback::new(move |_| { mode.set(Some(ModeEdition::NouvelleVersion(g.clone()))); edition.set(true); })>
                                "Nouvelle version"
                            </Bouton>
                            {move || couper.get().then(|| {
                                let g = a_coupure.clone();
                                g.map(|g| view! {
                                    <Bouton variante=Variante::Discret
                                        on_click=Callback::new(move |_| { coupure_cible.set(Some(g.clone())); coupure.set(true); })>
                                        "Changer la coupure matin / après-midi"
                                    </Bouton>
                                })
                            })}
                        </div>
                    }
                })
            })}
            {versions.into_iter().map(|g| {
                let (etat, ton) = etat_version(&g, aujourd_hui);
                let libres = modifiable(&g);
                let cibles: Vec<String> = if g.cibles.is_empty() {
                    vec!["Tout l'établissement, tous les jours".to_string()]
                } else {
                    g.cibles.iter().map(|c| libelle_cible(c, &sites, &niveaux)).collect()
                };
                let (g1, g2) = (g.clone(), g.clone());
                let (e1, e2) = (
                    format!("Remplacer la version du {} de la grille {}", g.valable_du.format("%d/%m/%Y"), g.code),
                    format!("Supprimer la version du {} de la grille {}", g.valable_du.format("%d/%m/%Y"), g.code),
                );
                let mut creneaux = g.creneaux.clone();
                creneaux.sort_by_key(|c| (c.ordre, c.heure_debut));
                view! {
                    <article class="ra-sous-carte">
                        <h3>
                            {g.libelle.clone()}" — "{libelle_validite(&g)}" "
                            <Badge libelle=etat ton=ton/>
                        </h3>
                        <p class="texte-attenue">
                            {format!("Coupure à {}", heure_courte(g.coupure_demi_journee))}
                            {g.motif.clone().map(|m| format!(" · {m}"))}
                        </p>
                        <ul class="ui-liste">{cibles.into_iter().map(|c| view! { <li class="ui-liste__element">{c}</li> }).collect_view()}</ul>
                        <div class="ra-tableau-conteneur">
                            <table class="ra-tableau">
                                <caption class="ui-sr">{format!("Créneaux de la version du {}", g.valable_du.format("%d/%m/%Y"))}</caption>
                                <thead>
                                    <tr>
                                        <th scope="col">"Code"</th>
                                        <th scope="col">"Créneau"</th>
                                        <th scope="col">"Horaires"</th>
                                        <th scope="col">"Nature"</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {creneaux.into_iter().map(|c| view! {
                                        <tr>
                                            <th scope="row">{c.code.clone()}</th>
                                            <td>{c.libelle.clone()}</td>
                                            <td>{format!("{} – {}", heure_courte(c.heure_debut), heure_courte(c.heure_fin))}</td>
                                            <td>{libelle_nature(&c.nature)}</td>
                                        </tr>
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                        {move || (gerer.get() && libres).then(|| {
                            let (g1, g2, e1, e2) = (g1.clone(), g2.clone(), e1.clone(), e2.clone());
                            view! {
                                <div class="ra-actions">
                                    <Bouton variante=Variante::Discret libelle_accessible=e1
                                        on_click=Callback::new(move |_| { mode.set(Some(ModeEdition::Remplacer(g1.clone()))); edition.set(true); })>"Remplacer"</Bouton>
                                    <Bouton variante=Variante::Discret libelle_accessible=e2
                                        on_click=Callback::new(move |_| { suppression_cible.set(Some(g2.clone())); suppression.set(true); })>"Supprimer"</Bouton>
                                </div>
                            }
                        })}
                    </article>
                }
            }).collect_view()}
        </section>
    }
}

/// « Site Collège · 6e · lundi, mardi ».
fn libelle_cible(c: &CibleGrilleDto, sites: &[SiteDto], niveaux: &[NiveauDto]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(s) = c.site_id {
        parts.push(
            sites
                .iter()
                .find(|x| x.id == s)
                .map(|x| x.libelle.clone())
                .unwrap_or_else(|| "Site inconnu".to_string()),
        );
    }
    if let Some(n) = c.niveau_id {
        parts.push(
            niveaux
                .iter()
                .find(|x| x.id == n)
                .map(|x| x.libelle.clone())
                .unwrap_or_else(|| "Niveau inconnu".to_string()),
        );
    }
    parts.push(libelle_jours(&c.jours));
    parts.join(" · ")
}

/// Une ligne de l'éditeur de créneaux : un signal par champ.
#[derive(Clone, Copy)]
struct LigneSignal {
    cle: u32,
    code: RwSignal<String>,
    libelle: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
    nature: RwSignal<String>,
}

impl LigneSignal {
    fn depuis(cle: u32, l: &LigneCreneau) -> Self {
        Self {
            cle,
            code: RwSignal::new(l.code.clone()),
            libelle: RwSignal::new(l.libelle.clone()),
            debut: RwSignal::new(l.debut.clone()),
            fin: RwSignal::new(l.fin.clone()),
            nature: RwSignal::new(l.nature.clone()),
        }
    }

    fn lire(&self) -> LigneCreneau {
        LigneCreneau {
            code: self.code.get_untracked(),
            libelle: self.libelle.get_untracked(),
            debut: self.debut.get_untracked(),
            fin: self.fin.get_untracked(),
            nature: self.nature.get_untracked(),
        }
    }
}

#[component]
fn DialogueGrille(
    ouvert: RwSignal<bool>,
    mode: RwSignal<Option<ModeEdition>>,
    sites: Signal<Vec<SiteDto>>,
    niveaux: Signal<Vec<NiveauDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (code, libelle, du, coupure_h, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (site, niveau) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let jours: Vec<(i16, &'static str, RwSignal<bool>)> = JOURS
        .iter()
        .map(|(n, l)| (*n, *l, RwSignal::new(false)))
        .collect();
    let jours_vue = jours.clone();
    let lignes = RwSignal::new(Vec::<LigneSignal>::new());
    let prochaine = RwSignal::new(0u32);
    // Durée de séance réglée par l'établissement, pour préremplir un créneau ajouté.
    let duree_seance = LocalResource::new(|| async {
        session::client()
            .parametres_etablissement()
            .await
            .ok()
            .and_then(|l| {
                l.into_iter()
                    .find(|p| p.cle == "structure.duree_seance_defaut_min")
                    .and_then(|p| p.valeur.as_i64())
            })
    });
    // Plusieurs cibles à l'origine : l'éditeur n'en gère qu'une, les autres sont conservées telles quelles.
    let cibles_gardees = RwSignal::new(None::<Vec<CibleGrilleDto>>);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    let nouvelle_cle = move || {
        let n = prochaine.get_untracked();
        prochaine.set(n + 1);
        n
    };
    Effect::new(move |_| {
        if ouvert.get() {
            erreurs.set(Vec::new());
            for (_, _, c) in &jours {
                c.set(false);
            }
            site.set(String::new());
            niveau.set(String::new());
            cibles_gardees.set(None);
            let modele: Option<GrilleStructureDto> = match mode.get_untracked() {
                Some(ModeEdition::NouvelleVersion(g)) | Some(ModeEdition::Remplacer(g)) => Some(g),
                _ => None,
            };
            let remplacement = matches!(mode.get_untracked(), Some(ModeEdition::Remplacer(_)));
            match &modele {
                Some(g) => {
                    code.set(g.code.clone());
                    libelle.set(g.libelle.clone());
                    coupure_h.set(heure_courte(g.coupure_demi_journee));
                    motif.set(if remplacement {
                        g.motif.clone().unwrap_or_default()
                    } else {
                        String::new()
                    });
                    du.set(if remplacement {
                        g.valable_du.format("%Y-%m-%d").to_string()
                    } else {
                        String::new()
                    });
                    let mut prefait: Vec<LigneSignal> = Vec::new();
                    for l in lignes_de(g) {
                        prefait.push(LigneSignal::depuis(nouvelle_cle(), &l));
                    }
                    lignes.set(prefait);
                    if g.cibles.len() > 1 {
                        cibles_gardees.set(Some(g.cibles.clone()));
                    } else if let Some(c) = g.cibles.first() {
                        site.set(c.site_id.map(|s| s.to_string()).unwrap_or_default());
                        niveau.set(c.niveau_id.map(|s| s.to_string()).unwrap_or_default());
                        for (n, _, case) in &jours {
                            case.set(c.jours.as_ref().is_some_and(|j| j.contains(n)));
                        }
                    }
                }
                None => {
                    code.set(String::new());
                    libelle.set(String::new());
                    coupure_h.set(String::new());
                    motif.set(String::new());
                    du.set(String::new());
                    lignes.set(vec![LigneSignal::depuis(
                        nouvelle_cle(),
                        &LigneCreneau::vide(),
                    )]);
                }
            }
        } else {
            envoye.set(false);
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let jours_cases = jours_vue.clone();
    let enregistrer = move |_| {
        let Some(m) = mode.get_untracked() else {
            return;
        };
        let saisies: Vec<LigneCreneau> = lignes
            .get_untracked()
            .iter()
            .map(LigneSignal::lire)
            .collect();
        let cibles = match cibles_gardees.get_untracked() {
            Some(c) => c,
            None => {
                let cochés: Vec<i16> = jours_cases
                    .iter()
                    .filter(|(_, _, c)| c.get_untracked())
                    .map(|(n, _, _)| *n)
                    .collect();
                composer_cible(&site.get_untracked(), &niveau.get_untracked(), &cochés)
            }
        };
        match m {
            ModeEdition::Remplacer(g) => match composer_remplacement(
                &libelle.get_untracked(),
                &coupure_h.get_untracked(),
                &motif.get_untracked(),
                &saisies,
                cibles,
            ) {
                Err(e) => erreurs.set(e),
                Ok(corps) => {
                    erreurs.set(Vec::new());
                    envoye.set(true);
                    ecriture.lancer(async move {
                        session::client()
                            .remplacer_grille_structure(g.id, &corps)
                            .await?;
                        Ok("Version remplacée.".to_string())
                    });
                }
            },
            ModeEdition::Nouvelle | ModeEdition::NouvelleVersion(_) => match composer_version(
                &code.get_untracked(),
                &libelle.get_untracked(),
                &du.get_untracked(),
                &coupure_h.get_untracked(),
                &motif.get_untracked(),
                &saisies,
                cibles,
                aujourdhui(),
            ) {
                Err(e) => erreurs.set(e),
                Ok(corps) => {
                    erreurs.set(Vec::new());
                    envoye.set(true);
                    ecriture.lancer(async move {
                        session::client()
                            .versionner_grille_structure(&corps)
                            .await?;
                        Ok("Version créée.".to_string())
                    });
                }
            },
        }
    };
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let options_sites = move || {
        let mut v = vec![(String::new(), "Tous les sites".to_string())];
        v.extend(
            sites
                .get()
                .into_iter()
                .map(|s| (s.id.to_string(), s.libelle)),
        );
        v
    };
    let options_niveaux = move || {
        let mut v = vec![(String::new(), "Tous les niveaux".to_string())];
        v.extend(
            niveaux
                .get()
                .into_iter()
                .map(|n| (n.id.to_string(), n.libelle)),
        );
        v
    };
    let remplacement =
        Signal::derive(move || matches!(mode.get(), Some(ModeEdition::Remplacer(_))));
    let figee_code = Signal::derive(move || {
        matches!(
            mode.get(),
            Some(ModeEdition::Remplacer(_)) | Some(ModeEdition::NouvelleVersion(_))
        )
    });
    view! {
        <Dialogue ouvert=ouvert titre="Grille horaire" id="dlg-grille-edition">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="gc-code" libelle="Code de la grille" valeur=code requis=true desactive=figee_code
                    aide="Commun à toutes les versions de la grille." erreur=erreur_de(erreurs, "gc-code")/>
                <ChampTexte id="gc-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "gc-libelle")/>
                <ChampTexte id="gc-du" libelle="Date d'effet" valeur=du genre="date" requis=true desactive=remplacement
                    aide="Aujourd'hui ou plus tard : le passé ne se réécrit pas." erreur=erreur_de(erreurs, "gc-du")/>
                <ChampTexte id="gc-coupure" libelle="Coupure matin / après-midi (facultative)" valeur=coupure_h genre="time"
                    aide="Vide : milieu de la pause méridienne, à défaut 12:30." erreur=erreur_de(erreurs, "gc-coupure")/>
                <ZoneTexte id="gc-motif" libelle="Motif (facultatif)" valeur=motif/>
                <fieldset>
                    <legend>"Créneaux"</legend>
                    {move || erreur_de(erreurs, "gc-creneaux").get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <For each=move || lignes.get() key=|l| l.cle let:l>
                        {
                            let natures = natures.clone();
                            let cle = l.cle;
                            view! {
                                <div class="mo-filtres">
                                    <ChampTexte id=format!("gc-c-code-{cle}") libelle="Code" valeur=l.code/>
                                    <ChampTexte id=format!("gc-c-lib-{cle}") libelle="Libellé" valeur=l.libelle/>
                                    <ChampTexte id=format!("gc-c-deb-{cle}") libelle="Début" valeur=l.debut genre="time"/>
                                    <ChampTexte id=format!("gc-c-fin-{cle}") libelle="Fin" valeur=l.fin genre="time"/>
                                    <Selection id=format!("gc-c-nat-{cle}") libelle="Nature" valeur=l.nature options=natures/>
                                    <Bouton variante=Variante::Discret libelle_accessible="Retirer ce créneau"
                                        on_click=Callback::new(move |_| lignes.update(|v| v.retain(|x| x.cle != cle)))>"Retirer"</Bouton>
                                </div>
                            }
                        }
                    </For>
                    <Bouton variante=Variante::Secondaire
                        on_click=Callback::new(move |_| {
                            let n = nouvelle_cle();
                            let duree = duree_seance.get_untracked().flatten().unwrap_or(55);
                            lignes.update(|v| {
                                let fin = v.last().map(|l| l.fin.get_untracked()).unwrap_or_default();
                                v.push(LigneSignal::depuis(n, &LigneCreneau::a_la_suite(&fin, duree)));
                            });
                        })>"Ajouter un créneau"</Bouton>
                </fieldset>
                <fieldset>
                    <legend>"S'applique à"</legend>
                    {move || match cibles_gardees.get() {
                        Some(c) => view! {
                            <p class="texte-attenue">{format!("Cette grille a {} cibles ; elles sont conservées telles quelles.", c.len())}</p>
                        }.into_any(),
                        None => {
                            let cases = jours_vue.clone();
                            view! {
                                <Selection id="gc-site" libelle="Site" valeur=site options=options_sites()/>
                                <Selection id="gc-niveau" libelle="Niveau" valeur=niveau options=options_niveaux()/>
                                <p class="texte-attenue">"Jours (aucun coché : tous les jours)"</p>
                                {cases.into_iter().map(|(n, l, c)| view! {
                                    <Case id=format!("gc-jour-{n}") libelle=l coche=c/>
                                }).collect_view()}
                            }.into_any()
                        }
                    }}
                </fieldset>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueCoupure(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<GrilleStructureDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (date, heure, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    Effect::new(move |_| {
        if ouvert.get() {
            if let Some(g) = cible.get_untracked() {
                heure.set(heure_courte(g.coupure_demi_journee));
            }
        } else {
            envoye.set(false);
            date.set(String::new());
            motif.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let enregistrer = move |_| {
        let Some(g) = cible.get_untracked() else {
            return;
        };
        let mut e: Vec<ErreurChamp> = Vec::new();
        let d = chrono::NaiveDate::parse_from_str(date.get_untracked().trim(), "%Y-%m-%d").ok();
        if d.is_none() {
            e.push(("gk-date", "La date n'est pas valide.".to_string()));
        }
        let h = lire_heure(&heure.get_untracked());
        if h.is_none() {
            e.push(("gk-heure", "L'heure n'est pas valide (08:00).".to_string()));
        }
        if !e.is_empty() {
            erreurs.set(e);
            return;
        }
        let m = motif.get_untracked();
        let corps = CoupureGrilleDto {
            a_partir_du: d.expect("vérifié"),
            coupure: h.expect("vérifié"),
            motif: (!m.trim().is_empty()).then(|| m.trim().to_string()),
        };
        erreurs.set(Vec::new());
        envoye.set(true);
        ecriture.lancer(async move {
            session::client()
                .coupure_grille_structure(&g.code, &corps)
                .await?;
            Ok("Coupure enregistrée.".to_string())
        });
    };
    view! {
        <Dialogue ouvert=ouvert titre="Changer la coupure matin / après-midi" id="dlg-grille-coupure">
            <p>{move || cible.get().map(|g| format!("Grille {}", g.code)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="gk-date" libelle="À partir du" valeur=date genre="date" requis=true erreur=erreur_de(erreurs, "gk-date")/>
                <ChampTexte id="gk-heure" libelle="Nouvelle coupure" valeur=heure genre="time" requis=true erreur=erreur_de(erreurs, "gk-heure")
                    aide="Ne peut pas tomber au milieu d'un cours."/>
                <ZoneTexte id="gk-motif" libelle="Motif (facultatif)" valeur=motif/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
