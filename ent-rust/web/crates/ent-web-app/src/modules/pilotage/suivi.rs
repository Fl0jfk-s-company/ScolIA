//! Vigies de tendance et objectifs de l'établissement. Le serveur confronte les vigies à la période et masque ce qui doit l'être ;
//! une vigie ou un objectif porte sur l'établissement, jamais sur une personne.

use chrono::NaiveDate;
use ent_types::pilotage::{
    FixerObjectifBody, IndicateurDto, StatutObjectifBody, SuivreAlerteBody, VigieDto,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::libelle_affiche;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// « 12,5 » ou « 12.5 » → 12.5.
fn lire_nombre(s: &str) -> Option<f64> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.0)
}

fn nombre(x: f64) -> String {
    format!("{x}").replace('.', ",")
}

fn options_indicateurs(catalogue: &[IndicateurDto]) -> Vec<(String, String)> {
    catalogue
        .iter()
        .filter(|i| super::modele::est_calcule(&i.code))
        .map(|i| (i.code.clone(), libelle_affiche(&i.libelle)))
        .collect()
}

fn nom_de(catalogue: &[IndicateurDto], code: &str) -> String {
    catalogue
        .iter()
        .find(|i| i.code == code)
        .map(|i| libelle_affiche(&i.libelle))
        .unwrap_or_else(|| code.to_string())
}

#[component]
pub fn Vigies(periode: Uuid, catalogue: Vec<IndicateurDto>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let lire = move || moteur.get().a_etablissement("pilotage.vigies.lire");
    let alertes = LocalResource::new(move || async move {
        if lire() {
            session::client().pil_alertes(periode).await
        } else {
            Ok(Vec::new())
        }
    });
    let vigies = LocalResource::new(move || async move {
        if lire() {
            session::client().pil_vigies().await
        } else {
            Ok(Vec::new())
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        vigies.refetch();
        alertes.refetch();
    }));
    let options = options_indicateurs(&catalogue);
    let code = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let sens = RwSignal::new("au_dessus".to_string());
    let seuil = RwSignal::new(String::new());
    let regle = RwSignal::new("seuil".to_string());
    let action = RwSignal::new(String::new());
    let catalogue = StoredValue::new(catalogue);
    let options = StoredValue::new(options);
    let regler = Callback::new(move |_| {
        let Some(s) = lire_nombre(&seuil.get_untracked()) else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide(
                    "Le seuil est un nombre positif.".into(),
                ))
            });
            return;
        };
        let b = VigieDto {
            indicateur_code: code.get_untracked(),
            sens: sens.get_untracked(),
            seuil: s,
            active: true,
            regle: regle.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_regler_vigie(&b).await?;
            Ok("Vigie enregistrée.".to_string())
        });
    });
    let suivre = move |id: Uuid, etat: &'static str| {
        let b = SuivreAlerteBody {
            etat: etat.into(),
            commentaire: Some(action.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().pil_suivre_alerte(id, &b).await?;
            action.set(String::new());
            Ok("Alerte mise à jour.".to_string())
        });
    };
    view! {
        <Show when=lire>
        <section aria-labelledby="pil-vigies">
            <h2 id="pil-vigies" class="vs-section-titre">"Vigies"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match alertes.get() {
                None => view! { <Squelette lignes=2 libelle="Vérification des vigies…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| alertes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune alerte sur cette période."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ZoneTexte id="pil-action" libelle="Ce qui est fait (obligatoire pour clore)" valeur=action/>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            let titre = format!(
                                "{} : {} ({} {}), du {}",
                                catalogue.with_value(|c| nom_de(c, &a.indicateur_code)),
                                nombre(a.valeur),
                                if a.sens == "au_dessus" { "seuil haut" } else { "seuil bas" },
                                nombre(a.seuil),
                                a.periode,
                            );
                            let etat = match a.etat.as_str() { "ouverte" => "Ouverte", "accusee" => "Prise en compte", _ => "Close" };
                            let niveau = if a.etat == "close" { Niveau::Info } else { Niveau::Avertissement };
                            view! { <li>
                                <Alerte niveau=niveau titre=titre>
                                    <p>{etat}{a.commentaire.map(|c| format!(" : {c}"))}</p>
                                </Alerte>
                                {(a.etat == "ouverte").then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| suivre(id, "accusee"))>"Prendre en compte"</Bouton> })}
                                {(a.etat != "close").then(|| view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| suivre(id, "close"))>"Clore"</Bouton> })}
                                {(a.etat == "close").then(|| view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| suivre(id, "ouverte"))>"Rouvrir"</Bouton> })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match vigies.get() {
                Some(Ok(l)) if !l.is_empty() => Some(view! {
                    <h3>"Règles en place"</h3>
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|v| {
                            let texte = format!(
                                "{} : {}{}",
                                catalogue.with_value(|c| nom_de(c, &v.indicateur_code)),
                                regle_en_clair(&v.regle, &v.sens, &nombre(v.seuil)),
                                if v.active { "" } else { " (désactivée)" },
                            );
                            let b = VigieDto { active: !v.active, ..v };
                            let libelle = if b.active { "Réactiver" } else { "Désactiver" };
                            view! { <li>
                                <span>{texte}</span>
                                {moteur.get_untracked().a_etablissement("pilotage.vigies.gerer").then(|| view! {
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        let b = b.clone();
                                        ecriture.lancer(async move {
                                            session::client().pil_regler_vigie(&b).await?;
                                            Ok("Vigie mise à jour.".to_string())
                                        });
                                    })>{libelle}</Bouton>
                                })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }),
                _ => None,
            }}
            {move || moteur.get().a_etablissement("pilotage.vigies.gerer").then(|| view! {
                <h3>"Ajouter ou modifier une règle"</h3>
                <Selection id="pil-vigie-indicateur" libelle="Indicateur" valeur=code options=options.get_value()/>
                <Selection id="pil-vigie-sens" libelle="Alerter quand la valeur passe" valeur=sens options=vec![("au_dessus".into(), "au-dessus du seuil".into()), ("en_dessous".into(), "en dessous du seuil".into())]/>
                <Selection id="pil-vigie-regle" libelle="Comparer à" valeur=regle options=vec![
                    ("seuil".into(), "un seuil fixe".into()),
                    ("ecart_3_ans".into(), "la moyenne des trois dernières années à la même date".into()),
                    ("trois_periodes".into(), "un seuil dépassé trois périodes de suite".into()),
                ]/>
                <ChampTexte id="pil-vigie-seuil" libelle="Seuil, ou écart toléré à la moyenne (en points pour un taux)" valeur=seuil/>
                <Bouton en_cours=ecriture.en_cours on_click=regler>"Enregistrer la vigie"</Bouton>
            })}
        </section>
        </Show>
    }
}

fn regle_en_clair(regle: &str, sens: &str, seuil: &str) -> String {
    let dessus = sens == "au_dessus";
    match regle {
        "ecart_3_ans" => format!(
            "alerte à plus de {seuil} {} de la moyenne des trois dernières années",
            if dessus { "au-dessus" } else { "en dessous" }
        ),
        "trois_periodes" => format!(
            "alerte après trois périodes de suite {} {seuil}",
            if dessus {
                "au-dessus de"
            } else {
                "en dessous de"
            }
        ),
        _ => format!(
            "alerte {} {seuil}",
            if dessus {
                "au-dessus de"
            } else {
                "en dessous de"
            }
        ),
    }
}

#[component]
pub fn Objectifs(periode: Uuid, catalogue: Vec<IndicateurDto>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let objectifs =
        LocalResource::new(move || async move { session::client().pil_objectifs(periode).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| objectifs.refetch()));
    let options = options_indicateurs(&catalogue);
    let code = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let intitule = RwSignal::new(String::new());
    let axe = RwSignal::new(String::new());
    let responsable = RwSignal::new(String::new());
    let depart = RwSignal::new(String::new());
    let cible = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let revise = RwSignal::new(None::<Uuid>);
    let adopte_le = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let catalogue = StoredValue::new(catalogue);
    let options = StoredValue::new(options);
    let fixer = Callback::new(move |_| {
        let (Some(c), Ok(d)) = (
            lire_nombre(&cible.get_untracked()),
            echeance.get_untracked().parse::<NaiveDate>(),
        ) else {
            ecriture.lancer(async move {
                Err(ent_web_api::ApiError::Invalide(
                    "La cible (un nombre) et l'échéance sont requises.".into(),
                ))
            });
            return;
        };
        let b = FixerObjectifBody {
            intitule: intitule.get_untracked(),
            axe: axe.get_untracked(),
            responsable: responsable.get_untracked(),
            indicateur_code: code.get_untracked(),
            valeur_depart: lire_nombre(&depart.get_untracked()),
            cible: c,
            echeance: d,
            precedent_id: revise.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_fixer_objectif(&b).await?;
            intitule.set(String::new());
            revise.set(None);
            Ok("Objectif enregistré.".to_string())
        });
    });
    let statuer = move |id: Uuid, statut: &'static str| {
        let b = StatutObjectifBody {
            statut: statut.into(),
            adopte_le: adopte_le.get_untracked().parse().ok(),
            texte: Some(texte.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().pil_statut_objectif(id, &b).await?;
            texte.set(String::new());
            Ok("Objectif mis à jour.".to_string())
        });
    };
    let gerer = move || moteur.get().a_etablissement("pilotage.objectifs.gerer");
    view! {
        <section aria-labelledby="pil-objectifs">
            <h2 id="pil-objectifs" class="vs-section-titre">"Objectifs de l'établissement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match objectifs.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des objectifs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| objectifs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun objectif fixé."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|o| {
                            let id = o.id;
                            let statut = match o.statut.as_str() {
                                "propose" => "proposé".to_string(),
                                "adopte" => format!("adopté{}", o.adopte_le.map(|d| format!(" le {}", d.format("%d/%m/%Y"))).unwrap_or_default()),
                                "atteint" => "atteint".to_string(),
                                _ => "abandonné".to_string(),
                            };
                            let trajectoire = format!(
                                "{}départ {}, sur la période {}, cible {} au {}",
                                if o.axe.is_empty() { String::new() } else { format!("{} · ", o.axe) },
                                o.valeur_depart.map(nombre).unwrap_or_else(|| "non figé".into()),
                                o.valeur_actuelle.map(nombre).unwrap_or_else(|| "—".into()),
                                nombre(o.cible),
                                o.echeance.format("%d/%m/%Y"),
                            );
                            let en_cours = matches!(o.statut.as_str(), "propose" | "adopte");
                            let indicateur = catalogue.with_value(|c| nom_de(c, &o.indicateur_code));
                            let copie = o.clone();
                            view! { <li>
                                <h3>{o.intitule}</h3>
                                <p>{format!("{indicateur}, version {}, {statut}", o.version)}</p>
                                <p class="champ-aide">{trajectoire}</p>
                                {(en_cours && gerer()).then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| statuer(id, "adopte"))>"Adopté"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| statuer(id, "atteint"))>"Atteint"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| statuer(id, "abandonne"))>"Abandonner"</Bouton>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        revise.set(Some(id));
                                        intitule.set(copie.intitule.clone());
                                        axe.set(copie.axe.clone());
                                        responsable.set(copie.responsable.clone());
                                        code.set(copie.indicateur_code.clone());
                                        depart.set(copie.valeur_depart.map(nombre).unwrap_or_default());
                                        cible.set(nombre(copie.cible));
                                        echeance.set(copie.echeance.to_string());
                                    })>"Réviser"</Bouton>
                                })}
                            </li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || gerer().then(|| view! {
                <ChampTexte id="pil-obj-adoption" libelle="Date d'adoption (pour « Adopté »)" genre="date" valeur=adopte_le/>
                <ChampTexte id="pil-obj-texte" libelle="Délibération, ou motif d'abandon" valeur=texte/>
                <h3>{move || if revise.get().is_some() { "Réviser l'objectif" } else { "Nouvel objectif" }}</h3>
                <ChampTexte id="pil-obj-intitule" libelle="Intitulé" valeur=intitule/>
                <ChampTexte id="pil-obj-axe" libelle="Axe du projet d'établissement" valeur=axe/>
                <ChampTexte id="pil-obj-responsable" libelle="Fonction responsable" valeur=responsable/>
                <Selection id="pil-obj-indicateur" libelle="Indicateur" valeur=code options=options.get_value()/>
                <ChampTexte id="pil-obj-depart" libelle="Valeur de départ (facultative)" valeur=depart/>
                <ChampTexte id="pil-obj-cible" libelle="Cible" valeur=cible/>
                <ChampTexte id="pil-obj-echeance" libelle="Échéance" genre="date" valeur=echeance/>
                <Bouton en_cours=ecriture.en_cours on_click=fixer>"Enregistrer l'objectif"</Bouton>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn un_seuil_se_lit_avec_une_virgule() {
        assert_eq!(super::lire_nombre(" 12,5 "), Some(12.5));
        assert_eq!(super::lire_nombre("-1"), None);
        assert_eq!(super::lire_nombre("abc"), None);
    }
}
