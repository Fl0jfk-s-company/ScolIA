//! Grève et tableau de crise (socle 15, A9, ABP-253 à 257) : se déclarer gréviste **après coup**, cocher les grévistes
//! d'une demi-journée, voir la liste du jour, annuler en lot leurs séances, suivre le tableau de crise, exporter les
//! jours à retenir.
//!
//! Le serveur juge : cocher et tableau de crise = `personnels.greve.gerer` ; liste des grévistes et export = qui lit la
//! nature (direction, secrétariat) ; annulation en lot = droit d'appliquer un lot à l'EDT. La nature « grève » est une
//! **opinion syndicale (art. 9)** : elle n'apparaît que dans la liste réservée, jamais dans le tableau de crise (des
//! nombres et des classes). Une grève ne se déclare jamais d'avance (R-11). Aucune retenue n'est calculée ici : l'export
//! donne les jours, la décision de retenue reste humaine.

use std::collections::HashSet;

use chrono::NaiveDate;
use ent_types::absences_personnels::{CocherGrevistesBody, GrevisteDto, TableauCriseDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EtatVide, Niveau, OptionSegment,
    Segmente, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::commun::{charger_noms, lancer_export, GardePersonnel};
use super::modele_heures::Noms;
use super::modele_rattrapages::{
    agents_coches, debut_de_mois, heures_greve, jour_de_greve, jour_lu, libelle_demi_journee,
    libelle_etat_greviste, mois_saisi, phrase_creneau, resume_annulation, resume_coche,
    ton_taux_impact,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui, date_complete};

#[component]
pub fn PageGreves() -> impl IntoView {
    view! {
        <Title text="Grève et tableau de crise"/>
        <GardePersonnel
            titre="Grève et tableau de crise"
            sous_titre="Se déclarer gréviste, cocher les grévistes du jour, suivre l'impact sur les cours."
        >
            <Contenu/>
        </GardePersonnel>
    }
}

fn jour_texte(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let auj = aujourdhui();
    let section = RwSignal::new("moi".to_string());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noms = charger_noms();
    let options = move || {
        let m = moteur.get();
        let mut o = vec![OptionSegment::new("moi", "Je me déclare gréviste")];
        if m.a("personnels.greve.gerer") {
            o.push(OptionSegment::new("cocher", "Cocher les grévistes"));
        }
        if m.a("personnels.absences.lire_nature") {
            o.push(OptionSegment::new("liste", "Liste et retenue"));
        }
        if m.a("personnels.greve.gerer") {
            o.push(OptionSegment::new("crise", "Tableau de crise"));
        }
        o
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="absp-onglets">
            {move || view! {
                <Segmente nom="absp-section-greves" legende="Section" options=options() valeur=section/>
            }}
        </div>
        {move || {
            let m = moteur.get();
            match section.get().as_str() {
                "cocher" if m.a("personnels.greve.gerer") => view! { <SectionCocher version=version noms=noms ecriture=ecriture auj=auj/> }.into_any(),
                "liste" if m.a("personnels.absences.lire_nature") => view! {
                    <SectionListe version=version noms=noms ecriture=ecriture auj=auj peut_annuler=m.a("edt.lot_appliquer")/>
                }.into_any(),
                "crise" if m.a("personnels.greve.gerer") => view! { <SectionCrise version=version auj=auj/> }.into_any(),
                _ => view! { <SectionMoi ecriture=ecriture auj=auj/> }.into_any(),
            }
        }}
    }
}

// ───────────────────────────── Je me déclare gréviste ─────────────────────────────

#[component]
fn SectionMoi(ecriture: Ecriture, auj: NaiveDate) -> impl IntoView {
    let jour = RwSignal::new(jour_texte(auj));
    let plage = RwSignal::new(false);
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let j = match jour_de_greve(&jour.get_untracked(), auj) {
            Ok(j) => j,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        let (d, f) = match heures_greve(
            plage.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) {
            Ok(h) => h,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().absp_declarer_greve(j, d, f).await?;
            Ok(format!(
                "Votre journée du {} est déclarée.",
                date_complete(j).to_lowercase()
            ))
        });
    };
    view! {
        <section class="absp-section" aria-labelledby="absp-greve-moi">
            <h2 id="absp-greve-moi" class="vs-section-titre">"Je me déclare gréviste"</h2>
            <p>
                "La déclaration se fait après coup : le jour même ou un jour passé, jamais d'avance. "
                "Si la direction vous avait déjà coché, vous confirmez simplement cette absence."
            </p>
            <form class="absp-formulaire" on:submit=envoyer>
                <ChampTexte id="absp-greve-moi-jour" libelle="Jour de grève" valeur=jour genre="date" requis=true/>
                <Case id="absp-greve-moi-plage" libelle="Une partie de la journée seulement (donner les heures)" coche=plage/>
                {move || plage.get().then(|| view! {
                    <ChampTexte id="absp-greve-moi-debut" libelle="Début" valeur=debut genre="time"/>
                    <ChampTexte id="absp-greve-moi-fin" libelle="Fin" valeur=fin genre="time"/>
                })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <p class="absp-actions"><Bouton soumettre=true>"Déclarer ma journée"</Bouton></p>
            </form>
            <Alerte niveau=Niveau::Info titre="Confidentialité">
                "Votre déclaration n'est visible que de la direction et du secrétariat. Aucun collègue ni aucune famille ne la voit."
            </Alerte>
        </section>
    }
}

// ───────────────────────────── Cocher les grévistes ─────────────────────────────

#[component]
fn SectionCocher(
    version: RwSignal<u32>,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
    auj: NaiveDate,
) -> impl IntoView {
    let jour = RwSignal::new(jour_texte(auj));
    let plage = RwSignal::new(false);
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let filtre = RwSignal::new(String::new());
    let coches = RwSignal::new(HashSet::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    let dernier = RwSignal::new(None::<String>);
    let ouvrir = RwSignal::new(false);
    // Les cases gardent leur propre état : après un envoi, la liste est reconstruite (clés nouvelles) pour que les
    // cases décochées ne restent pas affichées cochées alors que `coches` est vidé.
    let generation = RwSignal::new(0u32);
    let _ = version;
    let agents = Memo::new(move |_| noms.get().unwrap_or_default().options());
    let visibles = Memo::new(move |_| {
        let f = filtre.get().trim().to_lowercase();
        agents
            .get()
            .into_iter()
            .filter(|(_, n)| f.is_empty() || n.to_lowercase().contains(&f))
            .collect::<Vec<_>>()
    });
    let ordre = Memo::new(move |_| {
        agents
            .get()
            .iter()
            .filter_map(|(id, _)| Uuid::parse_str(id).ok())
            .collect::<Vec<_>>()
    });
    let masques = move || {
        let vus: HashSet<String> = visibles.get().into_iter().map(|(id, _)| id).collect();
        coches
            .get()
            .iter()
            .filter(|a| !vus.contains(&a.to_string()))
            .count()
    };
    let preparer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if let Err(m) = jour_de_greve(&jour.get_untracked(), auj) {
            erreur.set(Some(m));
            return;
        }
        if let Err(m) = heures_greve(
            plage.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) {
            erreur.set(Some(m));
            return;
        }
        if coches.with_untracked(HashSet::is_empty) {
            erreur.set(Some("Cochez au moins un agent.".into()));
            return;
        }
        erreur.set(None);
        ouvrir.set(true);
    };
    let envoyer = Callback::new(move |_| {
        let (Ok(j), Ok((d, f))) = (
            jour_de_greve(&jour.get_untracked(), auj),
            heures_greve(
                plage.get_untracked(),
                &debut.get_untracked(),
                &fin.get_untracked(),
            ),
        ) else {
            return;
        };
        let liste = agents_coches(&ordre.get_untracked(), &coches.get_untracked());
        let corps = CocherGrevistesBody {
            jour: j,
            heure_debut: d,
            heure_fin: f,
            agents: liste,
        };
        ecriture.lancer(async move {
            let r = session::client().absp_cocher_grevistes(&corps).await?;
            dernier.set(Some(resume_coche(&r)));
            coches.set(HashSet::new());
            generation.update(|g| *g += 1);
            Ok("Grévistes signalés.".to_string())
        });
    });
    view! {
        <section class="absp-section" aria-labelledby="absp-greve-cocher">
            <h2 id="absp-greve-cocher" class="vs-section-titre">"Cocher les grévistes"</h2>
            <p>
                "Une seule liste pour la demi-journée : chaque agent coché est signalé absent et doit confirmer. "
                "Jamais d'avance : le jour est celui d'aujourd'hui ou un jour passé."
            </p>
            <form class="absp-formulaire" on:submit=preparer>
                <ChampTexte id="absp-greve-cocher-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <Case id="absp-greve-cocher-plage" libelle="Une partie de la journée seulement (donner les heures, par exemple le matin)" coche=plage/>
                {move || plage.get().then(|| view! {
                    <ChampTexte id="absp-greve-cocher-debut" libelle="Début" valeur=debut genre="time"/>
                    <ChampTexte id="absp-greve-cocher-fin" libelle="Fin" valeur=fin genre="time"/>
                })}
                <ChampTexte id="absp-greve-cocher-filtre" libelle="Chercher un agent" valeur=filtre genre="search"/>
                <p class="absp-synthese" role="status">
                    {move || {
                        let n = coches.with(HashSet::len);
                        let m = masques();
                        let base = format!("{n} agent{} coché{}", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" });
                        if m > 0 { format!("{base}, dont {m} masqué{} par la recherche.", if m > 1 { "s" } else { "" }) } else { format!("{base}.") }
                    }}
                </p>
                <fieldset class="absp-cases">
                    <legend>"Agents"</legend>
                    {move || {
                        let v = visibles.get();
                        if v.is_empty() {
                            view! { <p class="texte-attenue">"Aucun agent ne correspond."</p> }.into_any()
                        } else {
                            view! {
                                <ul class="absp-liste-cases">
                                    <For
                                        each=move || {
                                            generation.track();
                                            visibles.get()
                                        }
                                        key=move |(id, _)| format!("{id}:{}", generation.get_untracked())
                                        children=move |(id, nom)| {
                                            let uid = Uuid::parse_str(&id).unwrap_or_default();
                                            let coche = RwSignal::new(coches.with_untracked(|c| c.contains(&uid)));
                                            Effect::new(move |_| {
                                                let c = coche.get();
                                                coches.update(|s| {
                                                    if c { s.insert(uid); } else { s.remove(&uid); }
                                                });
                                            });
                                            view! { <li><Case id=format!("absp-greve-agent-{id}") libelle=nom coche=coche/></li> }
                                        }
                                    />
                                </ul>
                            }
                            .into_any()
                        }
                    }}
                </fieldset>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <p class="absp-actions"><Bouton soumettre=true>"Signaler les grévistes cochés"</Bouton></p>
            </form>
            {move || dernier.get().map(|m| view! { <Alerte niveau=Niveau::Info titre="Dernier envoi">{m}</Alerte> })}
            <Confirmation
                ouvert=ouvrir
                id="absp-greve-cocher-confirmation"
                titre="Signaler ces agents comme grévistes ?"
                message="Chaque agent coché est signalé absent pour la journée ou la plage donnée et sera invité à confirmer. La liste n'est visible que de la direction et du secrétariat."
                libelle_confirmer="Signaler"
                on_confirmer=envoyer
            />
        </section>
    }
}

// ───────────────────────────── Liste du jour, annulation, retenue ─────────────────────────────

#[component]
fn SectionListe(
    version: RwSignal<u32>,
    noms: LocalResource<Noms>,
    ecriture: Ecriture,
    auj: NaiveDate,
    peut_annuler: bool,
) -> impl IntoView {
    let _ = noms;
    let jour = RwSignal::new(jour_texte(auj));
    let mois = RwSignal::new(jour_texte(debut_de_mois(auj))[..7].to_string());
    let erreur_export = RwSignal::new(None::<String>);
    let ouvrir_annulation = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let j = jour_lu(&jour.get());
        async move {
            match j {
                Ok(j) => session::client().absp_grevistes(j).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let annuler = Callback::new(move |_| {
        let Ok(j) = jour_lu(&jour.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            let b = session::client().absp_annuler_seances_greve(j).await?;
            Ok(resume_annulation(&b))
        });
    });
    let exporter = move |_| {
        let Ok(m) = mois_saisi(&mois.get_untracked()) else {
            erreur_export.set(Some("Indiquez le mois.".into()));
            return;
        };
        lancer_export(
            async move { session::client().absp_retenue_greve_csv(m).await },
            "jours-de-greve.csv",
            erreur_export,
            ecriture,
        );
    };
    view! {
        <section class="absp-section" aria-labelledby="absp-greve-liste">
            <h2 id="absp-greve-liste" class="vs-section-titre">"Grévistes du jour"</h2>
            <Alerte niveau=Niveau::Avertissement titre="Donnée sensible">
                "La liste des grévistes révèle une opinion (art. 9 du RGPD) : elle est réservée à la direction et au secrétariat, et chaque lecture est tracée."
            </Alerte>
            <ChampTexte id="absp-greve-liste-jour" libelle="Jour" valeur=jour genre="date"/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la liste…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Indiquez le jour."</p> }.into_any(),
                Some(Ok(Some(v))) if v.is_empty() => view! {
                    <EtatVide titre="Aucun gréviste ce jour-là" message="Aucune absence de grève n'est enregistrée pour cette date."/>
                }.into_any(),
                Some(Ok(Some(v))) => view! { <ListeGrevistes v=v noms=noms/> }.into_any(),
            }}
            {peut_annuler.then(|| view! {
                <p class="absp-actions">
                    <Bouton
                        variante=Variante::Danger
                        libelle_accessible="Annuler en lot les séances des grévistes de ce jour"
                        on_click=Callback::new(move |_| ouvrir_annulation.set(true))
                    >
                        "Annuler les séances des grévistes"
                    </Bouton>
                </p>
                <Confirmation
                    ouvert=ouvrir_annulation
                    id="absp-greve-annulation"
                    titre="Annuler les séances de ce jour ?"
                    message="Les séances des grévistes de ce jour sont annulées en lot, et leurs absences confirmées. Les familles et les élèves concernés sont prévenus par l'emploi du temps. Cette opération ne se rejoue pas à l'identique."
                    libelle_confirmer="Annuler les séances"
                    danger=true
                    on_confirmer=annuler
                />
            })}
        </section>
        <section class="absp-section" aria-labelledby="absp-greve-retenue">
            <h2 id="absp-greve-retenue" class="vs-section-titre">"Jours de grève du mois"</h2>
            <p>
                "L'export donne, par agent, les jours de grève du mois hors jours fermés. Il ne calcule aucune retenue : "
                "la décision reste humaine."
            </p>
            <ChampTexte id="absp-greve-retenue-mois" libelle="Mois" valeur=mois genre="month"/>
            {move || erreur_export.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <p class="absp-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter(()))>"Exporter les jours de grève (CSV)"</Bouton>
            </p>
        </section>
    }
}

#[component]
fn ListeGrevistes(v: Vec<GrevisteDto>, noms: LocalResource<Noms>) -> impl IntoView {
    let _ = noms;
    let n = v.len();
    view! {
        <p class="absp-synthese" role="status">{format!("{n} agent{} gréviste{}.", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" })}</p>
        <ul class="absp-liste">
            {v.into_iter().map(|g| {
                let debut = a_paris(g.debut);
                let fin = a_paris(g.fin);
                let quand = format!("{} de {} à {}", date_complete(debut.date()), debut.format("%H:%M"), fin.format("%H:%M"));
                view! {
                    <li class="absp-carte">
                        <div class="absp-carte__tete">
                            <strong class="absp-carte__titre">{g.agent.clone()}</strong>
                            <Badge libelle=libelle_etat_greviste(&g.etat)/>
                        </div>
                        <p class="absp-carte__detail">{quand}</p>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

// ───────────────────────────── Tableau de crise ─────────────────────────────

#[component]
fn SectionCrise(version: RwSignal<u32>, auj: NaiveDate) -> impl IntoView {
    let jour = RwSignal::new(jour_texte(auj));
    let tableau = LocalResource::new(move || {
        let _ = version.get();
        let j = jour_lu(&jour.get());
        async move {
            match j {
                Ok(j) => session::client().absp_tableau_crise(j).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        <section class="absp-section" aria-labelledby="absp-greve-crise">
            <h2 id="absp-greve-crise" class="vs-section-titre">"Tableau de crise"</h2>
            <p>"Des nombres et des classes : aucun nom, aucune nature d'absence."</p>
            <div class="absp-barre">
                <ChampTexte id="absp-greve-crise-jour" libelle="Jour" valeur=jour genre="date"/>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| tableau.refetch())>
                    "Actualiser"
                </Bouton>
            </div>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du tableau de crise…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Indiquez le jour."</p> }.into_any(),
                Some(Ok(Some(t))) => view! { <TableauCrise t=t/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableauCrise(t: TableauCriseDto) -> impl IntoView {
    let global = format!(
        "{} séance{} ce jour-là, dont {} touchée{} par une absence.",
        t.seances,
        if t.seances > 1 { "s" } else { "" },
        t.touchees,
        if t.touchees > 1 { "s" } else { "" }
    );
    if t.seances == 0 {
        return view! { <EtatVide titre="Aucune séance ce jour-là" message="L'emploi du temps ne prévoit pas de séance à cette date."/> }.into_any();
    }
    let classes = t.classes_sans_cours.clone();
    view! {
        <p class="absp-synthese" role="status">{global}</p>
        <table class="absp-tableau">
            <caption class="ui-sr">"Impact des absences, heure par heure"</caption>
            <thead>
                <tr>
                    <th scope="col">"Heure"</th>
                    <th scope="col">"Séances"</th>
                    <th scope="col">"Touchées"</th>
                    <th scope="col">"Remplacées"</th>
                    <th scope="col">"Non assurées"</th>
                    <th scope="col">"En attente"</th>
                    <th scope="col">"Impact"</th>
                </tr>
            </thead>
            <tbody>
                {t.creneaux.into_iter().map(|c| {
                    let phrase = phrase_creneau(&c);
                    view! {
                        <tr aria-label=phrase>
                            <th scope="row">{format!("{} – {}", c.heure_debut.format("%H:%M"), c.heure_fin.format("%H:%M"))}</th>
                            <td>{c.seances}</td>
                            <td>{c.touchees}</td>
                            <td>{c.remplacees}</td>
                            <td>{c.non_assurees}</td>
                            <td>{c.en_attente}</td>
                            <td><Badge libelle=format!("{} %", c.taux_impact_pct) ton=ton_taux_impact(c.taux_impact_pct)/></td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        <h3 class="vs-section-titre">"Classes sans aucun cours"</h3>
        {if classes.is_empty() {
            view! { <p class="texte-attenue">"Aucune classe n'est privée de cours."</p> }.into_any()
        } else {
            view! {
                <ul class="absp-liste">
                    {classes.into_iter().map(|c| view! {
                        <li class="absp-carte">
                            <strong class="absp-carte__titre">{c.classe.clone()}</strong>
                            <Badge libelle=libelle_demi_journee(&c.demi_journee) ton=ent_web_ui::TonEtat::Mal/>
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
    }
    .into_any()
}
