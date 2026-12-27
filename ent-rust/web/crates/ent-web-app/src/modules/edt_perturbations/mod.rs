//! `/web/edt/perturbations` : grève, sorties et intempéries, salle fermée et rattrapage (socle 10, lot T3).
//! Le serveur contrôle les droits (`edt.lot_appliquer`, `edt.modifier`) et rien n'est modifié sans aperçu.

pub mod modele;

use ent_types::edt_t3::{
    AjoutSeance, AjoutSeanceBody, GreveEdtBody, LotEdtBody, PropositionSalleDto, SalleFermeeBody,
    SeanceNonAssureeDto,
};
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::*;

#[component]
pub fn PagePerturbationsEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Perturbations de l'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Perturbations".to_string()
            sous_titre="Grève, sortie, intempéries, salle fermée, cours à rattraper. Un aperçu précède toujours l'application.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Greve/> <Lot/> <SalleFermee/> <Rattrapage/> }.into_any(),
        }}
    }
}

fn options(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter()
        .map(|(c, n)| (c.to_string(), n.to_string()))
        .collect()
}

/// Cases à cocher d'une liste (identifiant, libellé) ; renvoie les cochées à la demande.
type Cases = Vec<(Uuid, String, RwSignal<bool>)>;

fn cases(l: impl IntoIterator<Item = (Uuid, String)>) -> Cases {
    l.into_iter()
        .map(|(i, n)| (i, n, RwSignal::new(false)))
        .collect()
}

fn cochees(c: &Cases) -> Vec<Uuid> {
    c.iter()
        .filter(|x| x.2.get_untracked())
        .map(|x| x.0)
        .collect()
}

fn liste_cases(prefixe: &'static str, c: &Cases) -> impl IntoView {
    c.iter()
        .map(|(id, nom, coche)| view! { <Case id=format!("{prefixe}-{id}") libelle=nom.clone() coche=*coche/> })
        .collect_view()
}

#[component]
fn Greve() -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let demi = RwSignal::new("journee".to_string());
    let profs = RwSignal::new(Cases::new());
    // La demande telle qu'elle a été montrée : c'est elle, et rien d'autre, qui est appliquée.
    let apercu = RwSignal::new(None::<(GreveEdtBody, String)>);
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    // Un autre jour ou un autre moment : la liste ne vaut plus.
    Effect::new(move |_| {
        jour.track();
        demi.track();
        profs.set(Cases::new());
    });
    Effect::new(move |_| {
        profs.with(|l| l.iter().for_each(|x| x.2.track()));
        apercu.set(None);
    });
    let chercher = move |_| {
        apercu.set(None);
        let (j, d) = (date(&jour.get_untracked()), demi.get_untracked());
        ecr.lancer(async move {
            let Some(j) = j else {
                return Ok("Choisissez le jour.".to_string());
            };
            let l = session::client().candidats_greve(j, &d).await?;
            let n = l.len();
            profs.set(cases(l.into_iter().map(|c| {
                (c.user_id, format!("{} ({} cours)", c.nom, c.nb_seances))
            })));
            Ok(format!("{n} professeur(s) ont cours."))
        });
    };
    let preparer = move |_| {
        let Some(j) = date(&jour.get_untracked()) else {
            return;
        };
        let b = GreveEdtBody {
            jour: j,
            demi_journee: demi.get_untracked(),
            intervenants: profs.with_untracked(cochees),
            cle: None,
            apercu: true,
        };
        ecr.lancer(async move {
            if b.intervenants.is_empty() {
                return Ok("Cochez les professeurs absents.".to_string());
            }
            let r = session::client().greve_edt(&b).await?;
            // Une case changée pendant l'aperçu : il ne vaut plus.
            if profs.with_untracked(cochees) != b.intervenants
                || date(&jour.get_untracked()) != Some(b.jour)
                || demi.get_untracked() != b.demi_journee
            {
                return Ok("La saisie a changé : refaites l'aperçu.".to_string());
            }
            apercu.set(Some((b, bilan(&r.chiffres))));
            Ok("Aperçu prêt.".to_string())
        });
    };
    let appliquer = move |_| {
        let Some((mut b, _)) = apercu.get_untracked() else {
            return;
        };
        b.apercu = false;
        ecr.lancer(async move {
            let r = session::client().greve_edt(&b).await?;
            profs.set(Cases::new());
            Ok(format!("Cours annulés : {}", bilan(&r.chiffres)))
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="per-greve">
            <h2 id="per-greve">"Grève"</h2>
            <ChampTexte id="per-g-jour" libelle="Jour" genre="date" valeur=jour/>
            <Selection id="per-g-demi" libelle="Moment" valeur=demi options=options(&DEMI_JOURNEES)/>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(chercher)>"Voir les professeurs"</Bouton>
            <RetourEcriture ecriture=ecr/>
            {move || profs.with(|p| (!p.is_empty()).then(|| view! {
                <fieldset>
                    <legend>"Professeurs déclarés en grève (le motif affiché aux familles est « mouvement social », sans nom)"</legend>
                    {liste_cases("per-g", p)}
                </fieldset>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(preparer)>"Aperçu"</Bouton>
            }))}
            {move || apercu.get().map(|(_, t)| view! {
                <p role="status">{t}</p>
                <Bouton en_cours=ecr.en_cours on_click=Callback::new(appliquer)>"Annuler ces cours et prévenir"</Bouton>
            })}
        </section>
    }
}

#[component]
fn Lot() -> impl IntoView {
    let classes = LocalResource::new(|| async {
        let c = session::client();
        let annees = c.annees_statut().await?;
        let annee = crate::modules::edt_atelier::modele::annee_par_defaut(&annees);
        let mut v: Vec<(Uuid, String)> = c
            .cours_structure(Uuid::parse_str(&annee).ok(), false, false)
            .await?
            .into_iter()
            .filter_map(|x| x.classe_id.map(|id| (id, x.cible_code)))
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v.dedup();
        Ok::<_, ent_web_api::ApiError>(v)
    });
    view! {
        <section class="classe-section" aria-labelledby="per-lot">
            <h2 id="per-lot">"Sortie, intempéries ou événement"</h2>
            {move || match classes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <FormulaireLot classes=l/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireLot(classes: Vec<(Uuid, String)>) -> impl IntoView {
    let classes = cases(classes);
    let nature = RwSignal::new("annulation".to_string());
    let motif = RwSignal::new("sortie".to_string());
    let [du, au] = [(); 2].map(|()| RwSignal::new(String::new()));
    // La demande telle qu'elle a été montrée : c'est elle, et rien d'autre, qui est appliquée.
    let apercu = RwSignal::new(None::<(LotEdtBody, String)>);
    let dernier = RwSignal::new(None::<Uuid>);
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    let choisies = StoredValue::new(classes.clone());
    let lire = move || {
        corps_lot(
            &nature.get_untracked(),
            &motif.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &choisies.with_value(cochees),
        )
    };
    Effect::new(move |_| {
        for s in [nature, motif, du, au] {
            s.track();
        }
        choisies.with_value(|l| l.iter().for_each(|x| x.2.track()));
        apercu.set(None);
    });
    let preparer = move |_| {
        let b = lire();
        ecr.lancer(async move {
            let b = match b {
                Ok(b) => b,
                Err(m) => return Ok(m),
            };
            let texte = bilan(&session::client().apercu_lot_edt(&b).await?);
            // Une case changée pendant l'aperçu : il ne vaut plus.
            if lire().as_ref() != Ok(&b) {
                return Ok("La saisie a changé : refaites l'aperçu.".to_string());
            }
            apercu.set(Some((b, texte)));
            Ok("Aperçu prêt.".to_string())
        });
    };
    let appliquer = move |_| {
        let Some((b, _)) = apercu.get_untracked() else {
            return;
        };
        ecr.lancer(async move {
            let r = session::client().appliquer_lot_edt(&b).await?;
            apercu.set(None);
            dernier.set(r.lot_id);
            Ok(format!("Appliqué : {}", bilan(&r.chiffres)))
        });
    };
    let lever = move |lot: Uuid| {
        ecr.lancer(async move {
            session::client().lever_lot_edt(lot).await?;
            dernier.set(None);
            Ok("Lot annulé : les séances à venir sont rétablies.".to_string())
        });
    };
    view! {
        <Selection id="per-l-nature" libelle="Action" valeur=nature options=options(&NATURES)/>
        <Selection id="per-l-motif" libelle="Motif affiché" valeur=motif options=options(&MOTIFS)/>
        <ChampTexte id="per-l-du" libelle="Du" genre="date" valeur=du/>
        <ChampTexte id="per-l-au" libelle="Au (vide : le même jour)" genre="date" valeur=au/>
        <fieldset>
            <legend>"Classes concernées (aucune cochée : tout l'établissement)"</legend>
            {liste_cases("per-l", &classes)}
        </fieldset>
        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(preparer)>"Aperçu"</Bouton>
        <RetourEcriture ecriture=ecr/>
        {move || apercu.get().map(|(_, t)| view! {
            <p role="status">{t}</p>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(appliquer)>"Appliquer et prévenir"</Bouton>
        })}
        {move || dernier.get().map(|lot| view! {
            <Bouton variante=Variante::Danger en_cours=ecr.en_cours on_click=Callback::new(move |_| lever(lot))>"Annuler ce que je viens d'appliquer"</Bouton>
        })}
    }
}

#[component]
fn SalleFermee() -> impl IntoView {
    let salles = LocalResource::new(|| async { session::client().salles().await });
    view! {
        <section class="classe-section" aria-labelledby="per-salle">
            <h2 id="per-salle">"Salle fermée"</h2>
            {move || match salles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des salles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let noms: Vec<(Uuid, String)> = l.into_iter().map(|s| (s.id, s.libelle)).collect();
                    view! { <FormulaireSalle salles=noms/> }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn FormulaireSalle(salles: Vec<(Uuid, String)>) -> impl IntoView {
    let salle = RwSignal::new(salles.first().map(|s| s.0.to_string()).unwrap_or_default());
    let [du, au] = [(); 2].map(|()| RwSignal::new(String::new()));
    let props = RwSignal::new(Vec::<PropositionSalleDto>::new());
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    // Une autre salle ou d'autres dates : les propositions ne valent plus.
    Effect::new(move |_| {
        for s in [salle, du, au] {
            s.track();
        }
        props.set(Vec::new());
    });
    let noms = StoredValue::new(salles.clone());
    let nom = move |id: Uuid| {
        noms.with_value(|l| {
            l.iter()
                .find(|s| s.0 == id)
                .map_or_else(|| "salle inconnue".to_string(), |s| s.1.clone())
        })
    };
    let demande = move || {
        Some((
            Uuid::parse_str(&salle.get_untracked()).ok()?,
            periode(&du.get_untracked(), &au.get_untracked()),
        ))
    };
    let chercher = move |_| {
        props.set(Vec::new());
        let Some((s, p)) = demande() else { return };
        ecr.lancer(async move {
            let (d, a) = match p {
                Ok(p) => p,
                Err(m) => return Ok(m),
            };
            let l = session::client().propositions_salle_fermee(s, d, a).await?;
            if demande() != Some((s, Ok((d, a)))) {
                return Ok("La saisie a changé : relancez la recherche.".to_string());
            }
            let n = l.len();
            props.set(l);
            Ok(format!("{n} séance(s) à déplacer."))
        });
    };
    let appliquer = move |_| {
        let Some((s, Ok((d, a)))) = demande() else {
            return;
        };
        let b = SalleFermeeBody {
            du: d,
            au: a,
            propositions: props.with_untracked(|l| {
                l.iter()
                    .filter_map(|p| p.lieu_propose.map(|x| (p.seance_id, x)))
                    .collect()
            }),
            motif_public_code: None,
            cle: None,
        };
        ecr.lancer(async move {
            if b.propositions.is_empty() {
                return Ok("Aucune salle de remplacement à appliquer.".to_string());
            }
            let r = session::client().fermer_salle_edt(s, &b).await?;
            props.set(Vec::new());
            let mut t = format!("{} séance(s) changée(s) de salle.", r.appliquees.len());
            if let Some((_, c)) = r.refusees.first() {
                t.push_str(&format!(" {} refusée(s) : {}.", r.refusees.len(), refus(c)));
            }
            Ok(t)
        });
    };
    let options = salles
        .iter()
        .map(|s| (s.0.to_string(), s.1.clone()))
        .collect::<Vec<_>>();
    view! {
        <Selection id="per-s-salle" libelle="Salle fermée" valeur=salle options=options/>
        <ChampTexte id="per-s-du" libelle="Du" genre="date" valeur=du/>
        <ChampTexte id="per-s-au" libelle="Au (vide : le même jour)" genre="date" valeur=au/>
        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(chercher)>"Proposer d'autres salles"</Bouton>
        <RetourEcriture ecriture=ecr/>
        {move || props.with(|l| (!l.is_empty()).then(|| view! {
            <ul class="ui-liste">
                {l.iter().map(|p| {
                    let cible = p.lieu_propose.map_or_else(|| "aucune salle libre, à décider à la main".to_string(), nom);
                    view! { <li class="ui-liste__element">{format!("{}, {} élève(s) : {cible}", plage(p.jour, p.heure_debut, p.heure_fin), p.effectif)}</li> }
                }).collect_view()}
            </ul>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(appliquer)>"Appliquer les salles proposées"</Bouton>
        }))}
    }
}

#[component]
fn Rattrapage() -> impl IntoView {
    let [du, au] = [(); 2].map(|()| RwSignal::new(String::new()));
    let seances = RwSignal::new(Vec::<SeanceNonAssureeDto>::new());
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    let chercher = move |_| {
        let p = periode(&du.get_untracked(), &au.get_untracked());
        ecr.lancer(async move {
            let (d, a) = match p {
                Ok(p) => p,
                Err(m) => return Ok(m),
            };
            let l = session::client().seances_non_assurees(d, a).await?;
            let n = l.len();
            seances.set(l);
            Ok(format!("{n} cours non assuré(s)."))
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="per-ratt">
            <h2 id="per-ratt">"Cours à rattraper"</h2>
            <ChampTexte id="per-r-du" libelle="Du" genre="date" valeur=du/>
            <ChampTexte id="per-r-au" libelle="Au (deux mois au plus)" genre="date" valeur=au/>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(chercher)>"Voir les cours non assurés"</Bouton>
            <RetourEcriture ecriture=ecr/>
            {move || seances.with(|l| if l.is_empty() {
                view! { <EtatVide titre="Rien à afficher" message="Choisissez une période pour voir les cours non assurés."/> }.into_any()
            } else {
                view! { <ul class="ui-liste">{l.iter().cloned().map(|s| view! { <UneSeance seance=s/> }).collect_view()}</ul> }.into_any()
            })}
        </section>
    }
}

#[component]
fn UneSeance(seance: SeanceNonAssureeDto) -> impl IntoView {
    let id = seance.seance_id;
    let cours = seance.cours_id;
    let libelle = ligne_non_assuree(&seance);
    let plages = RwSignal::new(Vec::new());
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    let depuis = seance.jour;
    let proposer = move |_| {
        ecr.lancer(async move {
            // Les quatre semaines qui suivent le cours perdu.
            let fin = depuis + chrono::Duration::days(28);
            let l = session::client().plages_rattrapage(id, depuis, fin).await?;
            let n = l.len();
            plages.set(l);
            Ok(format!("{n} plage(s) libre(s)."))
        });
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{libelle}</span>
                <RetourEcriture ecriture=ecr/>
                {move || plages.with(|l: &Vec<ent_types::edt_t3::PlageRattrapageDto>| l.iter().take(8).cloned().map(|p| {
                    let texte = plage(p.jour, p.debut, p.fin);
                    view! {
                        <Bouton variante=Variante::Discret en_cours=ecr.en_cours desactive=Signal::derive(move || cours.is_none()) on_click=Callback::new(move |_| {
                            let Some(cours_id) = cours else { return };
                            let b = AjoutSeanceBody {
                                changement: AjoutSeance::Ajout { cours_id, jour: p.jour, heure_debut: p.debut, heure_fin: p.fin },
                                motif_public_code: "autre".to_string(),
                                cle: None,
                            };
                            ecr.lancer(async move {
                                let r = session::client().ajouter_seance_edt(&b).await?;
                                if r.applique {
                                    plages.set(Vec::new());
                                    Ok("Rattrapage ajouté à l'emploi du temps.".to_string())
                                } else {
                                    Ok(format!("Rattrapage impossible : {}.", refus(&r.conflits)))
                                }
                            });
                        })>{format!("Rattraper le {texte}")}</Bouton>
                    }
                }).collect_view())}
            </div>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(proposer)>"Proposer des plages"</Bouton>
        </li>
    }
}
