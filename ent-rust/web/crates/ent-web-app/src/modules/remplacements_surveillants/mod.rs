//! Remplacements de surveillants : `/web/personnels/remplacements-surveillants`. La vie scolaire ou la
//! direction propose des créneaux à des collègues ; chacun répond ; quelqu'un est retenu. Le serveur décide
//! des droits.

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use ent_types::personnels::AgentResumeDto;
use ent_types::remplacements_surveillants::*;
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

/// Créneaux saisis « 08:00-12:00 » séparés par des virgules.
fn lire_creneaux(s: &str) -> Option<Vec<CreneauSaisi>> {
    let v: Option<Vec<CreneauSaisi>> = s
        .split(',')
        .filter(|x| !x.trim().is_empty())
        .map(|x| {
            let (d, f) = x.trim().split_once('-')?;
            let lire = |h: &str| NaiveTime::parse_from_str(h.trim(), "%H:%M").ok();
            Some(CreneauSaisi {
                debut: lire(d)?,
                fin: lire(f)?,
            })
        })
        .collect();
    v.filter(|v| !v.is_empty())
}

#[component]
pub fn PageRemplacementsSurveillants() -> impl IntoView {
    let ctx = session::use_session();
    let demandes = LocalResource::new(|| async { session::client().rsv_lister().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demandes.refetch()));
    let moteur = use_droits_moteur();
    // Même règle que le serveur, qui reste juge : ces rôles, ou le droit de valider les absences.
    // La durée de conservation est à la main de la direction et de l'administration.
    let regle = move || {
        ctx.moi
            .get()
            .and_then(Result::ok)
            .is_some_and(|m| matches!(m.role.as_str(), "admin" | "direction"))
    };
    let gestion = move || {
        moteur.get().a("personnels.absences.valider")
            || ctx
                .moi
                .get()
                .and_then(Result::ok)
                .is_some_and(|m| matches!(m.role.as_str(), "admin" | "direction" | "cpe"))
    };
    view! {
        <Title text="Remplacements de surveillants"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Remplacements de surveillants".to_string()
            sous_titre="Proposer des créneaux, recueillir les disponibilités, retenir quelqu'un.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || gestion().then(|| view! { <NouvelleDemande ecriture=ecriture/> })}
        {move || regle().then(|| view! { <Conservation/> })}
        {move || match demandes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucun remplacement à pourvoir."/> }.into_any(),
            Some(Ok(l)) => {
                let gestion = gestion();
                l.into_iter().map(|d| view! { <Demande d=d gestion=gestion ecriture=ecriture/> }).collect_view().into_any()
            }
        }}
    }
}

#[component]
fn NouvelleDemande(ecriture: Ecriture) -> impl IntoView {
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let jour = RwSignal::new(String::new());
    let remplace = RwSignal::new(String::new());
    let mission = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let creneaux = RwSignal::new("08:00-12:00".to_string());
    let limite_jour = RwSignal::new(String::new());
    let limite_heure = RwSignal::new("18:00".to_string());
    let choisis = RwSignal::new(Vec::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = Callback::new(move |_| {
        let Ok(j) = NaiveDate::parse_from_str(&jour.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("Indiquez le jour.".into()));
            return;
        };
        let Some(c) = lire_creneaux(&creneaux.get_untracked()) else {
            erreur.set(Some(
                "Créneaux : par exemple « 08:00-12:00, 13:00-17:00 ».".into(),
            ));
            return;
        };
        let limite = format!(
            "{} {}",
            limite_jour.get_untracked(),
            limite_heure.get_untracked()
        );
        let Ok(limite) = NaiveDateTime::parse_from_str(&limite, "%Y-%m-%d %H:%M") else {
            erreur.set(Some(
                "Indiquez la date et l'heure limites de réponse.".into(),
            ));
            return;
        };
        erreur.set(None);
        let corps = NouvelleDemandeRemplacement {
            jour: j,
            remplace: remplace.get_untracked(),
            mission: mission.get_untracked(),
            lieu: Some(lieu.get_untracked()).filter(|l| !l.trim().is_empty()),
            limite: paris_vers_utc(limite),
            creneaux: c,
            destinataires: choisis.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().rsv_creer(&corps).await?;
            Ok("Demande envoyée aux personnes choisies.".to_string())
        });
    });
    let case = move |a: AgentResumeDto| {
        a.user_id.map(|u| {
            view! {
                <label class="ui-case">
                    <input type="checkbox" prop:checked=move || choisis.with(|v| v.contains(&u))
                        on:change=move |ev| {
                            let oui = event_target_checked(&ev);
                            choisis.update(|v| if oui { v.push(u) } else { v.retain(|x| *x != u) });
                        }/>
                    <span>{a.nom_affiche.clone()}{a.fonction_libelle.clone().map(|f| format!(" ({f})"))}</span>
                </label>
            }
        })
    };
    view! {
        <section class="classe-section" aria-labelledby="rsv-nouvelle">
            <h2 id="rsv-nouvelle">"Nouvelle demande"</h2>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <ChampTexte id="rsv-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
            <ChampTexte id="rsv-remplace" libelle="Personne remplacée" valeur=remplace requis=true/>
            <ChampTexte id="rsv-mission" libelle="Mission (étude, cantine, portail…)" valeur=mission requis=true/>
            <ChampTexte id="rsv-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <ChampTexte id="rsv-creneaux" libelle="Créneaux (début-fin, séparés par des virgules)" valeur=creneaux requis=true/>
            <ChampTexte id="rsv-limite-jour" libelle="Répondre avant le" genre="date" valeur=limite_jour requis=true/>
            <ChampTexte id="rsv-limite-heure" libelle="à" genre="time" valeur=limite_heure requis=true/>
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"Personnes à prévenir"</legend>
                {move || annuaire.get().and_then(Result::ok).map(|l| l.into_iter().filter_map(case).collect_view())}
            </fieldset>
            <Bouton en_cours=ecriture.en_cours on_click=envoyer>"Envoyer"</Bouton>
        </section>
    }
}

/// Durée pendant laquelle les demandes sont gardées (réglée par la direction).
#[component]
fn Conservation() -> impl IntoView {
    let lu = LocalResource::new(|| async { session::client().rsv_conservation().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    view! {
        <details class="classe-section">
            <summary>"Conservation des demandes"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || lu.get().and_then(Result::ok).map(|r| view! {
                <label class="ui-champ" for="rsv-garde">
                    <span class="ui-champ__libelle">"Garder chaque demande après son année scolaire"</span>
                    <select id="rsv-garde" class="ui-champ__controle" on:change=move |ev| {
                        let Ok(n) = event_target_value(&ev).parse::<i16>() else { return };
                        ecriture.lancer(async move {
                            session::client().rsv_regler_conservation(&ConservationRsvDto { annees_apres: n }).await?;
                            Ok("Durée enregistrée.".to_string())
                        });
                    }>
                        {(0..=5i16).map(|n| view! {
                            <option value=n.to_string() selected=n == r.annees_apres>{libelle_garde(n)}</option>
                        }).collect_view()}
                    </select>
                </label>
            })}
        </details>
    }
}

pub fn libelle_garde(n: i16) -> String {
    match n {
        0 => "Jusqu'à la fin de cette année scolaire".to_string(),
        1 => "Jusqu'à la fin de l'année scolaire suivante".to_string(),
        n => format!("Encore {n} années scolaires"),
    }
}

#[component]
fn Demande(d: DemandeRemplacementDto, gestion: bool, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let ouverte = d.etat == "ouverte";
    let invite = d.invite;
    let annuler = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().rsv_annuler(id).await?;
            Ok("Demande annulée.".to_string())
        });
    });
    let etat = match d.etat.as_str() {
        "ouverte" => "Ouverte",
        "close" => "Pourvue",
        _ => "Annulée",
    };
    view! {
        <article class="classe-section">
            <h2>{format!("{} : {}", d.jour.format("%d/%m/%Y"), d.mission)}</h2>
            <p class="texte-attenue">
                {format!("{etat}. Remplace {}{}. Réponses avant le {}.", d.remplace,
                    d.lieu.as_ref().map(|l| format!(", {l}")).unwrap_or_default(), date_heure_paris(d.limite))}
                {gestion.then(|| format!(" {} personne(s) prévenue(s).", d.invites))}
            </p>
            <ul class="ui-liste">
                {d.creneaux.into_iter().map(|c| view! { <Creneau demande=id c=c gestion=gestion invite=invite ouverte=ouverte ecriture=ecriture/> }).collect_view()}
            </ul>
            {(gestion && d.etat != "annulee").then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=annuler>"Annuler la demande"</Bouton>
            })}
        </article>
    }
}

#[component]
fn Creneau(
    demande: Uuid,
    c: CreneauRemplacementDto,
    gestion: bool,
    /// Prévenu pour cette demande : peut répondre, même s'il est aussi de la gestion.
    invite: bool,
    ouverte: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let creneau = c.id;
    let horaire = format!("{} - {}", c.debut.format("%H:%M"), c.fin.format("%H:%M"));
    let repondre = move |disponible: bool| {
        Callback::new(move |_| {
            let corps = ReponsesRemplacementBody {
                reponses: vec![(creneau, disponible)],
            };
            ecriture.lancer(async move {
                session::client().rsv_repondre(demande, &corps).await?;
                Ok("Réponse enregistrée.".to_string())
            });
        })
    };
    let choisir = move |user_id: Option<Uuid>| {
        Callback::new(move |_| {
            let corps = ChoisirRemplacantBody {
                creneau_id: creneau,
                user_id,
            };
            ecriture.lancer(async move {
                session::client().rsv_choisir(demande, &corps).await?;
                Ok("Choix enregistré.".to_string())
            });
        })
    };
    let retenu = c.retenu.clone();
    let reponses = c.reponses.clone();
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{horaire}</span>
                {retenu.map(|n| view! { <span class="ui-liste__detail">{format!("Retenu : {n}")}</span> })}
                {reponses.into_iter().map(|r| {
                    let oui = r.disponible;
                    let nom = r.nom.clone();
                    view! {
                        <span class="ui-liste__detail">
                            {if gestion { format!("{nom} : {}", if oui { "disponible" } else { "indisponible" }) }
                             else { (if oui { "Vous êtes disponible" } else { "Vous n'êtes pas disponible" }).to_string() }}
                            {(gestion && oui).then(|| view! {
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire
                                    libelle_accessible=format!("Retenir {nom}") on_click=choisir(Some(r.user_id))>"Retenir"</Bouton>
                            })}
                        </span>
                    }
                }).collect_view()}
            </div>
            {(invite && ouverte).then(|| view! {
                <div class="ui-dialogue__actions">
                    <Bouton taille=Taille::Compacte on_click=repondre(true)>"Disponible"</Bouton>
                    <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=repondre(false)>"Pas disponible"</Bouton>
                </div>
            })}
            {(gestion && c.retenu.is_some()).then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=choisir(None)>"Revenir sur le choix"</Bouton>
            })}
        </li>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn creneaux_saisis() {
        assert_eq!(
            super::lire_creneaux("08:00-12:00, 13:00-17:00").map(|v| v.len()),
            Some(2)
        );
        assert!(super::lire_creneaux("8h-12h").is_none());
        assert!(super::lire_creneaux(" ").is_none());
    }
}
