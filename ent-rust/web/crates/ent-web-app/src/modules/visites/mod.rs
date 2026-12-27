//! Visites d'une journée (socle 6, lot P10, PRS-125) : `/web/personnels/visites`. La direction ouvre, prolonge et clôt ;
//! l'enseignant visité voit qui vient et ce qui a été lu ; le visiteur lit ce qui lui est ouvert, ce jour-là seulement.
//! Le serveur décide des droits, des dates et du contenu.

pub mod modele;

use ent_types::personnels_temporaires::{
    ContenuVisiteDto, OuvrirVisiteBody, VisiteDto, VisiteLectureDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::VISITES;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};
use modele::{
    a_inviter, etat_visite, libelle_lecture, libelle_nature, options_natures, ouverte,
    phrase_lectures, phrase_periode, LECTURES,
};

#[component]
pub fn PageVisites() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Visites"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Visites".to_string()
            sous_titre="Inspection, formateur, tuteur extérieur : une lecture limitée, pour la journée.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! {
                <MesVisites/>
                <Visites/>
            }.into_any(),
        }}
    }
}

/// Rappel à poser sur une page que le visiteur et l'enseignant visité ouvrent : rien s'il n'y a pas de visite ouverte.
#[component]
pub fn RappelVisites() -> impl IntoView {
    let mes = LocalResource::new(|| async { session::client().mes_visites().await });
    let concerne = LocalResource::new(|| async { session::client().visites().await });
    let une = move |r: Option<Result<Vec<VisiteDto>, ApiError>>| {
        r.and_then(Result::ok)
            .is_some_and(|l| l.iter().any(ouverte))
    };
    view! {
        {move || (une(mes.get()) || une(concerne.get())).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Une visite est prévue ou en cours.">
                <LienBouton href=VISITES.to_string() variante=Variante::Secondaire>"Voir les visites"</LienBouton>
            </Alerte>
        })}
    }
}

// ---------------------------------------------------------------------------------------------
// Le visiteur
// ---------------------------------------------------------------------------------------------

/// Rien si je ne suis le visiteur d'aucune visite.
#[component]
fn MesVisites() -> impl IntoView {
    let mes = LocalResource::new(|| async { session::client().mes_visites().await });
    let contenu = RwSignal::new(None::<(String, ContenuVisiteDto)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    view! {
        {move || match mes.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <section class="rva-section" aria-labelledby="vis-miennes">
                    <h2 id="vis-miennes" class="vs-section-titre">"Mes visites"</h2>
                    <p class="texte-attenue">"Chaque lecture est notée et visible de l'enseignant."</p>
                    <RetourEcriture ecriture=ecriture/>
                    <ul class="rva-lignes">
                        {l.into_iter().map(|v| view! { <MaVisite v=v contenu=contenu ecriture=ecriture/> }).collect_view()}
                    </ul>
                    {move || contenu.get().map(|(titre, c)| view! { <Contenu titre=titre c=c/> })}
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn MaVisite(
    v: VisiteDto,
    contenu: RwSignal<Option<(String, ContenuVisiteDto)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (etat, ton) = etat_visite(&v.etat);
    let id = v.id;
    let actif = v.etat == "actif";
    let lectures = v.lectures.clone();
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{format!("Classe de {}", v.enseignant)}</strong>
                <Badge libelle=etat ton=ton/>
                <span class="texte-attenue">{phrase_periode(v.jour_du, v.jour_au)}</span>
            </div>
            {actif.then(|| v.cours.into_iter().map(|c| {
                let nom = format!("{} {}", c.libelle, c.public);
                view! {
                    <p>{nom.clone()}</p>
                    <div class="rva-ligne__actions">
                        {lectures.iter().map(|l| {
                            let (code, cours, quoi) = (l.clone(), c.cours_id, libelle_lecture(l));
                            let titre = format!("{quoi} : {nom}");
                            let aria = titre.clone();
                            let lire = Callback::new(move |_| {
                                let (code, titre) = (code.clone(), titre.clone());
                                ecriture.lancer(async move {
                                    let r = session::client().visite_lire(id, cours, &code).await?;
                                    contenu.set(Some((titre, r)));
                                    Ok(format!("{quoi} : ouvert ci-dessous."))
                                });
                            });
                            view! {
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=aria
                                    en_cours=ecriture.en_cours on_click=lire>{quoi}</Bouton>
                            }
                        }).collect_view()}
                    </div>
                }
            }).collect_view())}
        </li>
    }
}

#[component]
fn Contenu(titre: String, c: ContenuVisiteDto) -> impl IntoView {
    let vide = c.entrees.is_empty()
        && c.travaux.is_empty()
        && c.etapes.is_empty()
        && c.seances.is_empty()
        && c.eleves.is_empty();
    view! {
        <section class="rva-section" aria-labelledby="vis-contenu">
            <h3 id="vis-contenu">{titre}</h3>
            {vide.then(|| view! { <EtatVide titre="Rien à lire" message="Rien n'est publié ou partagé pour ce cours."/> })}
            <ul class="rva-lignes">
                {c.entrees.into_iter().map(|e| view! {
                    <li class="rva-ligne">
                        <strong>{format!("{} · {}", date_longue(e.jour), e.titre.unwrap_or_else(|| "Séance".into()))}</strong>
                        <p class="vis-texte">{e.contenu}</p>
                        {(!e.notions.is_empty()).then(|| view! { <p class="texte-attenue">{format!("Notions : {}", e.notions.join(", "))}</p> })}
                    </li>
                }).collect_view()}
                {c.travaux.into_iter().map(|t| view! {
                    <li class="rva-ligne">
                        <strong>{format!("Travail pour le {} · {}", date_longue(t.echeance_jour), t.titre)}</strong>
                        <p class="vis-texte">{t.consigne}</p>
                    </li>
                }).collect_view()}
                {c.etapes.into_iter().map(|e| view! {
                    <li class="rva-ligne">
                        <strong>{format!("{} · {}", e.progression, e.titre)}</strong>
                        <span class="texte-attenue">{match e.duree_seances { 1 => " 1 séance".to_string(), n => format!(" {n} séances") }}</span>
                        <p class="vis-texte">{e.notions}</p>
                    </li>
                }).collect_view()}
                {c.seances.into_iter().map(|s| view! {
                    <li class="rva-ligne">
                        <strong>{format!("{} de {} à {}", date_longue(s.jour), s.heure_debut.format("%H h %M"), s.heure_fin.format("%H h %M"))}</strong>
                        {s.salle.map(|x| view! { <span class="texte-attenue">{format!(" salle {x}")}</span> })}
                        {(s.statut == "annulee").then(|| view! { <Badge libelle="Annulée" ton=ent_web_ui::TonEtat::Avertissement/> })}
                    </li>
                }).collect_view()}
                {c.eleves.into_iter().map(|e| view! { <li>{format!("{} {}", e.nom, e.prenom)}</li> }).collect_view()}
            </ul>
        </section>
    }
}

// ---------------------------------------------------------------------------------------------
// La direction et l'enseignant visité
// ---------------------------------------------------------------------------------------------

#[component]
fn Visites() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().peut_ouvrir_acces_temporaire());
    let liste = LocalResource::new(|| async { session::client().visites().await });
    let lectures = RwSignal::new(None::<(Uuid, Vec<VisiteLectureDto>)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="rva-section" aria-labelledby="vis-liste">
            <h2 id="vis-liste" class="vs-section-titre">
                {move || match gere.get() { true => "Visites de l'établissement", false => "Visites dans ma classe" }}
            </h2>
            <RetourEcriture ecriture=ecriture/>
            {move || gere.get().then(|| view! { <Ouvrir ecriture=ecriture/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des visites…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune visite" message="Aucune visite n'est prévue."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rva-lignes">
                        {l.into_iter().map(|v| view! { <Ligne v=v gere=gere lectures=lectures ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ligne(
    v: VisiteDto,
    gere: Memo<bool>,
    lectures: RwSignal<Option<(Uuid, Vec<VisiteLectureDto>)>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = v.id;
    let (etat, ton) = etat_visite(&v.etat);
    let (active, prolongeable, inviter) = (ouverte(&v), v.prolongeable, a_inviter(&v));
    let fiche = StoredValue::new(format!("/web/personnels/agents/{}", v.visiteur_agent_id));
    let cours = v
        .cours
        .iter()
        .map(|c| format!("{} {}", c.libelle, c.public))
        .collect::<Vec<_>>()
        .join(", ");
    let quoi = v
        .lectures
        .iter()
        .map(|l| libelle_lecture(l))
        .collect::<Vec<_>>()
        .join(", ");
    let voir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let l = session::client().visite_lectures(id).await?;
            lectures.set(Some((id, l)));
            Ok("Lectures affichées.".to_string())
        });
    });
    let prolonger = Callback::new(move |_| {
        ecriture.lancer(async move {
            let v = session::client().visite_prolonger(id).await?;
            Ok(format!(
                "Visite prolongée jusqu'au {}. L'enseignant est prévenu.",
                v.jour_au.format("%d/%m/%Y")
            ))
        });
    });
    let clore = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().visite_clore(id).await?;
            Ok("Visite close : le visiteur ne peut plus rien lire.".to_string())
        });
    });
    view! {
        <li class="rva-ligne">
            <div class="rva-ligne__tete">
                <strong>{format!("{} chez {}", v.visiteur, v.enseignant)}</strong>
                <span class="texte-attenue">{libelle_nature(&v.nature)}</span>
                <Badge libelle=etat ton=ton/>
                <span class="texte-attenue">{phrase_periode(v.jour_du, v.jour_au)}</span>
            </div>
            <p>{format!("{cours} : {quoi}")}</p>
            {move || (gere.get() && inviter).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Ce visiteur n'a pas encore de compte.">
                    <LienBouton href=fiche.get_value() variante=Variante::Secondaire>"L'inviter depuis sa fiche"</LienBouton>
                </Alerte>
            })}
            <div class="rva-ligne__actions">
                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=voir>{phrase_lectures(v.nb_lectures)}</Bouton>
                {move || (gere.get() && prolongeable).then(|| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=prolonger>"Un jour de plus"</Bouton>
                })}
                {move || (gere.get() && active).then(|| view! {
                    <Bouton variante=Variante::Danger taille=Taille::Compacte en_cours=ecriture.en_cours on_click=clore>"Clore maintenant"</Bouton>
                })}
            </div>
            {move || lectures.get().filter(|(x, l)| *x == id && !l.is_empty()).map(|(_, l)| view! {
                <ul class="rva-constats">
                    {l.into_iter().map(|x| view! { <li>{format!("{} : {}, {}", date_heure_paris(x.le), libelle_lecture(&x.lecture), x.cours)}</li> }).collect_view()}
                </ul>
            })}
        </li>
    }
}

/// Le visiteur se choisit dans l'annuaire : une personne extérieure y est d'abord accueillie, avec sa date de fin.
#[component]
fn Ouvrir(ecriture: Ecriture) -> impl IntoView {
    let agents = LocalResource::new(|| async {
        session::client()
            .annuaire_personnel("", "actif,prevu")
            .await
    });
    let visiteur = RwSignal::new(String::new());
    let enseignant = RwSignal::new(String::new());
    let nature = RwSignal::new("inspection".to_string());
    let jour = RwSignal::new(aujourdhui().to_string());
    let lectures: StoredValue<Vec<(&'static str, RwSignal<bool>)>> =
        StoredValue::new(LECTURES.map(|(c, _)| (c, RwSignal::new(true))).to_vec());
    let ouvrir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let choix = |s: RwSignal<String>, manque: &str| {
                Uuid::parse_str(&s.get_untracked()).map_err(|_| ApiError::Invalide(manque.into()))
            };
            let b = OuvrirVisiteBody {
                agent_id: choix(visiteur, "choisissez le visiteur")?,
                nature: nature.get_untracked(),
                agent_concerne_id: choix(enseignant, "choisissez l'enseignant visité")?,
                cours_ids: Vec::new(),
                lectures: lectures
                    .get_value()
                    .into_iter()
                    .filter(|(_, s)| s.get_untracked())
                    .map(|(c, _)| c.to_string())
                    .collect(),
                jour: chrono::NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d")
                    .map_err(|_| ApiError::Invalide("indiquez le jour de la visite".into()))?,
            };
            let v = session::client().visite_ouvrir(&b).await?;
            Ok(format!(
                "Visite prévue. {} vient d'être prévenu(e).",
                v.enseignant
            ))
        });
    });
    view! {
        <details class="vis-ouvrir">
            <summary>"Prévoir une visite"</summary>
            {move || match agents.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'annuaire…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agents.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir".to_string()))
                        .chain(l.into_iter().map(|a| (a.agent_id.to_string(), a.nom_affiche)))
                        .collect();
                    view! {
                        <div class="vis-formulaire">
                            <Selection id="vis-nature" libelle="Raison" valeur=nature options=options_natures()/>
                            <Selection id="vis-visiteur" libelle="Visiteur" valeur=visiteur options=options.clone()/>
                            <Selection id="vis-enseignant" libelle="Enseignant visité" valeur=enseignant options=options/>
                            <ChampTexte id="vis-jour" libelle="Jour de la visite" valeur=jour genre="date" requis=true/>
                        </div>
                        <fieldset class="vis-lectures">
                            <legend>"Il pourra lire"</legend>
                            {LECTURES.into_iter().zip(lectures.get_value()).map(|((code, libelle), (_, coche))| view! {
                                <Case id=format!("vis-l-{code}") libelle=libelle coche=coche/>
                            }).collect_view()}
                        </fieldset>
                        <p class="texte-attenue">
                            "Une personne extérieure doit d'abord avoir une fiche : "
                            <a href="/web/personnels/arrivee">"l'accueillir"</a>
                            ", avec le jour de la visite comme date de fin."
                        </p>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=ouvrir>"Ouvrir et prévenir l'enseignant"</Bouton>
                    }.into_any()
                }
            }}
        </details>
    }
}
