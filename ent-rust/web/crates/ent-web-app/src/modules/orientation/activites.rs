//! Activités d'orientation : liste, création, publication (participants calculés à la date), public visé, encadrants,
//! intervenants, pointage de la présence, tenue, bilan et annulation avec motif (R-OR5, R-OR7).

use chrono::{NaiveDate, NaiveTime};
use ent_web_api::{ActiviteOri, ActiviteResumeOri, ParticipationOri, SaisieActiviteOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    libelle_etat_activite, libelle_inscription, libelle_presence, paris_vers_utc, plage_fr,
    utc_vers_paris,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const ETATS: [(&str, &str); 6] = [
    ("", "Tous les états"),
    ("brouillon", "Brouillons"),
    ("publiee", "Publiées"),
    ("tenue", "Tenues"),
    ("bilan", "Avec bilan"),
    ("annulee", "Annulées"),
];

fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "publiee" | "tenue" | "bilan" => TonEtat::Ok,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn Activites(annee: Uuid) -> impl IntoView {
    let etat = RwSignal::new(String::new());
    let rafraichir = RwSignal::new(0_u32);
    let ouverte = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let e = etat.get();
        let _ = rafraichir.get();
        async move {
            session::client()
                .ori_activites(annee, Some(e.as_str()).filter(|x| !x.is_empty()))
                .await
        }
    });
    let options: Vec<(String, String)> = ETATS
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section class="fgc-section" aria-labelledby="ori-act">
            <h2 id="ori-act" class="vs-section-titre">"Activités d'orientation"</h2>
            <Selection id="ori-act-etat" libelle="État" valeur=etat options=options/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des activités…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune activité" message="Créez la première activité de l'année."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <Ligne a=a ouverte=ouverte rafraichir=rafraichir/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Nouvelle activité"</summary>
                <Creation annee=annee ouverte=ouverte rafraichir=rafraichir/>
            </details>
        </section>
    }
}

#[component]
fn Ligne(
    a: ActiviteResumeOri,
    ouverte: RwSignal<Option<Uuid>>,
    rafraichir: RwSignal<u32>,
) -> impl IntoView {
    let id = a.id;
    view! {
        <article class="fgc-section">
            <h3 class="vs-sous-titre">
                {a.titre.clone()} " "
                <Badge libelle=libelle_etat_activite(&a.etat) ton=ton_etat(&a.etat)/>
            </h3>
            <p>
                {plage_fr(a.debut, a.fin)} " · " {a.type_libelle.clone()}
                {a.lieu.clone().map(|l| view! { " · " {l} })}
                " · " {if a.mode_public == "impose" { "Public imposé".to_string() } else { "Sur volontariat".to_string() }}
                {a.capacite.map(|c| view! { " · " {a.inscrits} "/" {c} " inscrits" })}
                {(a.en_attente > 0).then(|| view! { " · " {a.en_attente} " en attente" })}
            </p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                ouverte.update(|o| *o = if *o == Some(id) { None } else { Some(id) });
            })>
                {move || if ouverte.get() == Some(id) { "Fermer" } else { "Ouvrir" }}
            </Bouton>
            {move || (ouverte.get() == Some(id)).then(|| view! { <Detail id=id rafraichir=rafraichir/> })}
        </article>
    }
}

/// Saisie commune à la création et à la modification.
#[derive(Clone, Copy)]
struct Champs {
    type_id: RwSignal<String>,
    titre: RwSignal<String>,
    jour: RwSignal<String>,
    debut: RwSignal<String>,
    fin: RwSignal<String>,
    lieu: RwSignal<String>,
    capacite: RwSignal<String>,
    mode: RwSignal<String>,
    description: RwSignal<String>,
}

impl Champs {
    fn vide() -> Self {
        Self {
            type_id: RwSignal::new(String::new()),
            titre: RwSignal::new(String::new()),
            jour: RwSignal::new(String::new()),
            debut: RwSignal::new("09:00".to_string()),
            fin: RwSignal::new("12:00".to_string()),
            lieu: RwSignal::new(String::new()),
            capacite: RwSignal::new(String::new()),
            mode: RwSignal::new("impose".to_string()),
            description: RwSignal::new(String::new()),
        }
    }

    fn depuis(a: &ActiviteOri) -> Self {
        let c = Self::vide();
        let ((jd, hd), (_, hf)) = (utc_vers_paris(a.resume.debut), utc_vers_paris(a.resume.fin));
        c.type_id.set(a.resume.type_id.to_string());
        c.titre.set(a.resume.titre.clone());
        c.jour.set(jd.to_string());
        c.debut.set(hd.format("%H:%M").to_string());
        c.fin.set(hf.format("%H:%M").to_string());
        c.lieu.set(a.resume.lieu.clone().unwrap_or_default());
        c.capacite
            .set(a.resume.capacite.map(|x| x.to_string()).unwrap_or_default());
        c.mode.set(a.resume.mode_public.clone());
        c.description.set(a.description.clone().unwrap_or_default());
        c
    }

    /// Lit la saisie : erreur lisible sinon. Une activité tient sur un seul jour dans l'écran (les stages se gèrent à part).
    fn lire(&self, version: i32) -> Result<SaisieActiviteOri, String> {
        let type_id = self
            .type_id
            .get_untracked()
            .parse::<Uuid>()
            .map_err(|_| "Choisissez un type d'activité.".to_string())?;
        let jour = self
            .jour
            .get_untracked()
            .trim()
            .parse::<NaiveDate>()
            .map_err(|_| "Jour au format AAAA-MM-JJ.".to_string())?;
        let d = self
            .debut
            .get_untracked()
            .trim()
            .parse::<NaiveTime>()
            .or_else(|_| NaiveTime::parse_from_str(self.debut.get_untracked().trim(), "%H:%M"));
        let f = self
            .fin
            .get_untracked()
            .trim()
            .parse::<NaiveTime>()
            .or_else(|_| NaiveTime::parse_from_str(self.fin.get_untracked().trim(), "%H:%M"));
        let (d, f) = (
            d.map_err(|_| "Heure de début : HH:MM.".to_string())?,
            f.map_err(|_| "Heure de fin : HH:MM.".to_string())?,
        );
        if f <= d {
            return Err("La fin suit le début.".to_string());
        }
        let capacite = match self.capacite.get_untracked().trim() {
            "" => None,
            c => Some(
                c.parse::<i32>()
                    .map_err(|_| "Capacité : un nombre entier.".to_string())?,
            ),
        };
        let opt = |s: String| Some(s.trim().to_string()).filter(|x| !x.is_empty());
        Ok(SaisieActiviteOri {
            type_id,
            titre: self.titre.get_untracked().trim().to_string(),
            description: opt(self.description.get_untracked()),
            debut: paris_vers_utc(jour, d),
            fin: paris_vers_utc(jour, f),
            lieu: opt(self.lieu.get_untracked()),
            capacite,
            mode_public: self.mode.get_untracked(),
            version,
        })
    }
}

#[component]
fn Formulaire(
    champs: Champs,
    prefixe: String,
    libelle_bouton: &'static str,
    ecriture: Ecriture,
    version: i32,
    envoyer: Callback<SaisieActiviteOri>,
) -> impl IntoView {
    let types = LocalResource::new(|| async { session::client().ori_types(false).await });
    let erreur = RwSignal::new(None::<String>);
    let prefixe_type = format!("{prefixe}-type");
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match champs.lire(version) {
            Ok(s) => {
                erreur.set(None);
                envoyer.run(s);
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let modes = vec![
        (
            "impose".to_string(),
            "Public imposé (tous les élèves visés)".to_string(),
        ),
        (
            "volontaires".to_string(),
            "Sur volontariat (capacité limitée)".to_string(),
        ),
    ];
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            {move || match types.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des types…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().map(|t| (t.id.to_string(), t.libelle.clone())).collect();
                    if champs.type_id.get_untracked().is_empty() {
                        if let Some((v, _)) = options.first() {
                            champs.type_id.set(v.clone());
                        }
                    }
                    view! { <Selection id=prefixe_type.clone() libelle="Type d'activité" valeur=champs.type_id options=options requis=true/> }.into_any()
                }
            }}
            <ChampTexte id=format!("{prefixe}-titre") libelle="Titre" valeur=champs.titre requis=true/>
            <ChampTexte id=format!("{prefixe}-jour") libelle="Jour" valeur=champs.jour genre="date" requis=true/>
            <ChampTexte id=format!("{prefixe}-debut") libelle="Début (heure de Paris)" valeur=champs.debut genre="time" requis=true/>
            <ChampTexte id=format!("{prefixe}-fin") libelle="Fin (heure de Paris)" valeur=champs.fin genre="time" requis=true/>
            <ChampTexte id=format!("{prefixe}-lieu") libelle="Lieu" valeur=champs.lieu/>
            <Selection id=format!("{prefixe}-mode") libelle="Public" valeur=champs.mode options=modes/>
            <ChampTexte id=format!("{prefixe}-capacite") libelle="Capacité (obligatoire sur volontariat)" valeur=champs.capacite genre="number"/>
            <ZoneTexte id=format!("{prefixe}-desc") libelle="Description" valeur=champs.description/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>{libelle_bouton}</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Creation(
    annee: Uuid,
    ouverte: RwSignal<Option<Uuid>>,
    rafraichir: RwSignal<u32>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| rafraichir.update(|n| *n += 1)));
    let champs = Champs::vide();
    let envoyer = Callback::new(move |s: SaisieActiviteOri| {
        ecriture.lancer(async move {
            let a = session::client().ori_activite_creer(annee, &s).await?;
            ouverte.set(Some(a.resume.id));
            Ok(
                "Activité créée en brouillon : indiquez le public visé, puis publiez-la."
                    .to_string(),
            )
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Formulaire champs=champs prefixe="ori-nouv".to_string() libelle_bouton="Créer l'activité" ecriture=ecriture version=0 envoyer=envoyer/>
    }
}

#[component]
fn Detail(id: Uuid, rafraichir: RwSignal<u32>) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().ori_activite(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        rafraichir.update(|n| *n += 1);
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match detail.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(a)) => view! { <Fiche a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(a: ActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let (id, version, etat) = (a.resume.id, a.resume.version, a.resume.etat.clone());
    let motif = RwSignal::new(String::new());
    let bilan = RwSignal::new(a.bilan.clone().unwrap_or_default());
    let brouillon = etat == "brouillon";
    let modifiable = matches!(etat.as_str(), "brouillon" | "publiee");
    let peut_participants = !brouillon;
    let champs = Champs::depuis(&a);
    let envoyer = Callback::new(move |s: SaisieActiviteOri| {
        ecriture.lancer(async move {
            session::client().ori_activite_modifier(id, &s).await?;
            Ok("Activité enregistrée.".to_string())
        });
    });
    view! {
        {a.description.clone().map(|d| view! { <p>{d}</p> })}
        {a.motif_annulation.clone().map(|m| view! { <Alerte niveau=Niveau::Info titre=format!("Annulée : {m}")/> })}
        <h4 class="vs-sous-titre">"Public visé"</h4>
        <Public a=a.clone() ecriture=ecriture/>
        <h4 class="vs-sous-titre">"Encadrants et intervenants"</h4>
        <Equipe a=a.clone() ecriture=ecriture/>
        <div class="fgc-actions">
            {brouillon.then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_activite_publier(id, version).await?;
                        Ok("Activité publiée : les participants sont établis.".to_string())
                    });
                })>"Publier l'activité"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_activite_supprimer(id).await?;
                        Ok("Brouillon supprimé.".to_string())
                    });
                })>"Supprimer le brouillon"</Bouton>
            })}
            {(etat == "publiee").then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_activite_tenir(id, version).await?;
                        Ok("Activité marquée comme tenue.".to_string())
                    });
                })>"Marquer comme tenue"</Bouton>
            })}
        </div>
        {peut_participants.then(|| view! { <Participants id=id mode=a.resume.mode_public.clone() actif=matches!(etat.as_str(), "publiee" | "tenue") ecriture=ecriture/> })}
        {matches!(etat.as_str(), "tenue" | "bilan").then(|| view! {
            <h4 class="vs-sous-titre">"Bilan"</h4>
            <form class="fgc-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let b = bilan.get_untracked();
                ecriture.lancer(async move {
                    session::client().ori_activite_bilan(id, b.trim(), version).await?;
                    Ok("Bilan enregistré.".to_string())
                });
            } novalidate=true>
                <ZoneTexte id=format!("ori-bilan-{id}") libelle="Retour sur l'activité (2000 caractères au plus)" valeur=bilan requis=true/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le bilan"</Bouton>
                </div>
            </form>
        })}
        {modifiable.then(|| view! {
            <details>
                <summary>"Modifier l'activité"</summary>
                <Formulaire champs=champs prefixe=format!("ori-mod-{id}") libelle_bouton="Enregistrer" ecriture=ecriture version=version envoyer=envoyer/>
            </details>
            <details>
                <summary>"Annuler l'activité"</summary>
                <form class="fgc-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    let m = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().ori_activite_annuler(id, m.trim(), version).await?;
                        Ok("Activité annulée.".to_string())
                    });
                } novalidate=true>
                    <ChampTexte id=format!("ori-annul-{id}") libelle="Motif de l'annulation" valeur=motif requis=true/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Annuler l'activité"</Bouton>
                    </div>
                </form>
            </details>
        })}
    }
}

#[component]
fn Public(a: ActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let id = a.resume.id;
    let brouillon = a.resume.etat == "brouillon";
    let annee = a.resume.annee_id;
    let choix = RwSignal::new(String::new());
    let referentiel = LocalResource::new(move || async move {
        let c = session::client();
        let niveaux = c.niveaux().await?;
        let classes = c
            .classes_annee(annee, chrono::Utc::now().date_naive())
            .await?;
        let groupes = c.groupes_admin(Some(annee)).await?;
        let mut o: Vec<(String, String)> = Vec::new();
        o.extend(
            niveaux
                .iter()
                .filter(|n| n.actif)
                .map(|n| (format!("n:{}", n.id), format!("Niveau {}", n.libelle))),
        );
        o.extend(
            classes
                .iter()
                .map(|k| (format!("c:{}", k.id), format!("Classe {}", k.libelle))),
        );
        o.extend(
            groupes
                .iter()
                .map(|g| (format!("g:{}", g.id), format!("Groupe {}", g.libelle))),
        );
        Ok::<_, ent_web_api::ApiError>(o)
    });
    view! {
        {if a.public.is_empty() { view! { <p>"Aucun public visé pour l'instant."</p> }.into_any() } else { view! {
            <ul>
                {a.public.iter().map(|p| {
                    let pid = p.id;
                    view! {
                        <li>
                            {p.libelle.clone()}
                            {brouillon.then(|| view! { " " <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().ori_public_retirer(id, pid).await?;
                                    Ok("Public retiré.".to_string())
                                });
                            })>"Retirer"</Bouton> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        }.into_any() }}
        {brouillon.then(|| view! {
            {move || match referentiel.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiel.refetch())/> }.into_any(),
                Some(Ok(o)) => view! {
                    <Selection id=format!("ori-pub-{id}") libelle="Ajouter un niveau, une classe ou un groupe" valeur=choix options=o/>
                }.into_any(),
            }}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let v = choix.get_untracked();
                let Some((k, u)) = v.split_once(':') else { return };
                let Ok(u) = u.parse::<Uuid>() else { return };
                let (n, c, g) = match k { "n" => (Some(u), None, None), "c" => (None, Some(u), None), _ => (None, None, Some(u)) };
                ecriture.lancer(async move {
                    session::client().ori_public_ajouter(id, n, c, g).await?;
                    Ok("Public ajouté.".to_string())
                });
            })>"Ajouter ce public"</Bouton>
        })}
        {(!brouillon).then(|| view! { <p>"Le public est figé après la publication : pour le changer, annulez l'activité et recréez-la."</p> })}
    }
}

#[component]
fn Equipe(a: ActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let id = a.resume.id;
    let close = matches!(a.resume.etat.as_str(), "annulee" | "bilan");
    let recherche = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let choix = RwSignal::new(String::new());
    let intervenants =
        LocalResource::new(|| async { session::client().ori_intervenants(false).await });
    let iv_choix = RwSignal::new(String::new());
    let rechercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = recherche.get_untracked();
        leptos::task::spawn_local(async move {
            if let Ok(l) = session::client().personnes_rechercher(q.trim()).await {
                let v: Vec<(Uuid, String)> = l
                    .into_iter()
                    .filter(|p| p.personne.fusionnee_dans.is_none())
                    .map(|p| {
                        (
                            p.personne.id,
                            format!(
                                "{} {}",
                                p.personne.prenom.unwrap_or_default(),
                                p.personne.nom
                            )
                            .trim()
                            .to_string(),
                        )
                    })
                    .collect();
                if let Some((i, _)) = v.first() {
                    choix.set(i.to_string());
                }
                trouves.set(v);
            }
        });
    };
    view! {
        <ul>
            {a.encadrants.iter().map(|e| {
                let p = e.personne_id;
                let nom = format!("{} {}", e.prenom.clone().unwrap_or_default(), e.nom).trim().to_string();
                view! {
                    <li>
                        <strong>{nom}</strong> " (encadrant) "
                        {(!close).then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().ori_encadrant_retirer(id, p).await?;
                                Ok("Encadrant retiré.".to_string())
                            });
                        })>"Retirer"</Bouton>})}
                    </li>
                }
            }).collect_view()}
            {a.intervenants.iter().map(|i| {
                let iv = i.intervenant.id;
                view! {
                    <li>
                        <strong>{i.intervenant.nom.clone()}</strong>
                        {i.intervenant.structure.clone().map(|s| view! { " (" {s} ")" })}
                        " " {if i.confirme_le.is_some() { view! { <Badge libelle="Confirmé" ton=TonEtat::Ok/> }.into_any() } else { view! { <Badge libelle="À confirmer" ton=TonEtat::Avertissement/> }.into_any() }}
                        " "
                        {(!close).then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().ori_intervenant_delier(id, iv).await?;
                                Ok("Intervenant retiré de l'activité.".to_string())
                            });
                        })>"Retirer"</Bouton>})}
                    </li>
                }
            }).collect_view()}
        </ul>
        {(!close).then(|| view! {
            <form class="fgc-formulaire" on:submit=rechercher novalidate=true>
                <ChampTexte id=format!("ori-enc-q-{id}") libelle="Chercher un encadrant (nom, deux lettres au moins)" valeur=recherche/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true>"Chercher"</Bouton>
                </div>
            </form>
            {move || {
                let v = trouves.get();
                (!v.is_empty()).then(|| {
                    let options: Vec<(String, String)> = v.into_iter().map(|(i, n)| (i.to_string(), n)).collect();
                    view! {
                        <Selection id=format!("ori-enc-{id}") libelle="Personne trouvée" valeur=choix options=options/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(p) = choix.get_untracked().parse::<Uuid>() else { return };
                            ecriture.lancer(async move {
                                session::client().ori_encadrant_ajouter(id, p).await?;
                                Ok("Encadrant ajouté.".to_string())
                            });
                        })>"Ajouter comme encadrant"</Bouton>
                    }
                })
            }}
            {move || match intervenants.get() {
                Some(Ok(l)) if !l.is_empty() => {
                    let options: Vec<(String, String)> = l.iter().map(|i| (i.id.to_string(), i.nom.clone())).collect();
                    view! {
                        <Selection id=format!("ori-ivl-{id}") libelle="Intervenant extérieur" valeur=iv_choix options=options/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(i) = iv_choix.get_untracked().parse::<Uuid>() else { return };
                            ecriture.lancer(async move {
                                session::client().ori_intervenant_lier(id, i, false).await?;
                                Ok("Intervenant ajouté à l'activité.".to_string())
                            });
                        })>"Ajouter l'intervenant"</Bouton>
                    }.into_any()
                }
                _ => ().into_any(),
            }}
        })}
    }
}

#[component]
fn Participants(id: Uuid, mode: String, actif: bool, ecriture: Ecriture) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().ori_participations(id).await });
    let pointage = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let _ = (mode, ecriture);
    view! {
        <h4 class="vs-sous-titre">"Participants"</h4>
        <RetourEcriture ecriture=pointage/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des participants…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => view! { <p>"Liste réservée aux encadrants et à la direction."</p> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun participant" message="Les élèves affectés au public visé apparaissent ici après la publication."/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| view! { <Participant id=id p=p actif=actif ecriture=pointage/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Participant(id: Uuid, p: ParticipationOri, actif: bool, ecriture: Ecriture) -> impl IntoView {
    let eleve = p.eleve_id;
    let attente = p.inscription == "attente";
    let bouton = move |presence: &'static str, libelle: &'static str| {
        view! {
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_pointer(id, eleve, presence).await?;
                    Ok("Présence enregistrée.".to_string())
                });
            })>{libelle}</Bouton>
        }
    };
    view! {
        <p>
            <strong>{p.nom.clone()} " " {p.prenom.clone()}</strong>
            {p.classe.clone().map(|c| view! { " (" {c} ")" })}
            " · " {libelle_inscription(&p.inscription)} " · "
            <Badge libelle=libelle_presence(&p.presence) ton={match p.presence.as_str() { "present" => TonEtat::Ok, "absent" => TonEtat::Mal, "excuse" => TonEtat::Avertissement, _ => TonEtat::Neutre }}/>
            " "
            {(actif && !attente).then(|| view! {
                {bouton("present", "Présent")} " " {bouton("absent", "Absent")} " " {bouton("excuse", "Excusé")} " " {bouton("inconnue", "Effacer")}
            })}
        </p>
    }
}
