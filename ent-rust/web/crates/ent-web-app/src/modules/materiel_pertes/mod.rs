//! Pertes et dégradations (socle 44, lot RM6) : déclarer, décider après la proposition du barème, contester, transmettre.
//! Aucune règle ici : le serveur décide des droits, des montants admis et des délais.

mod modele;

use ent_types::materiel_pertes::{
    BaremeSaisieDto, CalculPerteDto, ContestationPerteDto, DecisionPerteDto, DeclarationPerteDto,
    DossierPerteDto, PertesTableauDto, ReglagePertesDto, RevuePerteDto, TransmissionPerteDto,
};
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{centimes, euros, ligne_dossier, options, CATEGORIES, GRAVITES, NATURES};

#[component]
pub fn PagePertes() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().pertes_tableau().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <Title text="Pertes et dégradations"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Pertes et dégradations".to_string()
            sous_titre="Rien n'est dû sans une décision, et elle se conteste.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! { <Contenu t=t ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu(t: PertesTableauDto, ecriture: Ecriture) -> impl IntoView {
    let gerer = t.gerer;
    let delai = t.reglage.contestation_jours;
    let a_transmettre: Vec<Uuid> = t
        .dossiers
        .iter()
        .filter(|d| {
            d.decision.as_deref() == Some("facturer")
                && d.transmis_le.is_none()
                && d.issue.as_deref() != Some("annulee")
                && (d.contestation.is_none() || d.issue.is_some())
        })
        .map(|d| d.id)
        .collect();
    let prets: Vec<(String, String)> = t
        .prets
        .iter()
        .map(|p| {
            (
                p.pret_id.to_string(),
                format!("{} · {} · {}", p.etiquette, p.libelle, p.personne),
            )
        })
        .collect();
    let pret = RwSignal::new(prets.first().map(|p| p.0.clone()).unwrap_or_default());
    let nature = RwSignal::new("perte".to_string());
    let description = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let export = RwSignal::new(None::<String>);
    let natures: &[(&str, &str)] = if gerer { &NATURES } else { &NATURES[..2] };
    view! {
        <section aria-labelledby="pertes-dossiers">
            <h2 id="pertes-dossiers" class="vs-section-titre">"Dossiers"</h2>
            <p class="texte-attenue">{format!("Contestation possible pendant {delai} jours après la décision.")}</p>
            {t.dossiers.is_empty().then(|| view! { <p class="texte-attenue">"Aucun dossier."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {t.dossiers.into_iter().map(|d| view! { <Dossier d=d gerer=gerer ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
        {(!prets.is_empty()).then(|| view! {
            <section aria-labelledby="pertes-declarer">
                <h2 id="pertes-declarer" class="vs-section-titre">"Déclarer"</h2>
                <Selection id="per-pret" libelle="Prêt concerné" valeur=pret options=prets/>
                <Selection id="per-nature" libelle="Nature" valeur=nature options=options(natures)/>
                <ZoneTexte id="per-desc" libelle="Ce qui s'est passé" valeur=description/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(pret_id) = pret.get_untracked().parse::<Uuid>() else { return };
                    let s = DeclarationPerteDto {
                        pret_id,
                        nature: nature.get_untracked(),
                        gravite: None,
                        description: Some(description.get_untracked()).filter(|x| !x.trim().is_empty()),
                    };
                    ecriture.lancer(async move {
                        session::client().pertes_declarer(&s).await?;
                        Ok("Déclaration enregistrée.".to_string())
                    })
                })>"Déclarer"</Bouton>
            </section>
        })}
        {(gerer && !a_transmettre.is_empty()).then(|| {
            let n = a_transmettre.len();
            view! {
                <section aria-labelledby="pertes-transmettre">
                    <h2 id="pertes-transmettre" class="vs-section-titre">"Transmettre à la facturation"</h2>
                    <p class="texte-attenue">{format!("{n} dossier(s). ScolIA n'émet pas de facture : un tableau est produit pour le logiciel de facturation.")}</p>
                    <ChampTexte id="per-ref" libelle="Référence de l'envoi" valeur=reference/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let s = TransmissionPerteDto { dossier_ids: a_transmettre.clone(), reference: reference.get_untracked() };
                        ecriture.lancer(async move {
                            let r = session::client().pertes_transmettre(&s).await?;
                            export.set(Some(r.csv));
                            Ok(format!("{} dossier(s) transmis. Copiez le tableau affiché.", r.lignes))
                        })
                    })>"Produire le tableau"</Bouton>
                </section>
            }
        })}
        {move || export.get().map(|csv| view! { <pre aria-label="Tableau à copier">{csv}</pre> })}
        {gerer.then(|| view! { <Baremes l=t.baremes ecriture=ecriture/> })}
        {gerer.then(|| view! { <Reglages r=t.reglage ecriture=ecriture/> })}
    }
}

#[component]
fn Dossier(d: DossierPerteDto, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let texte = ligne_dossier(&d);
    let (id, version) = (d.id, d.version);
    let valeur = RwSignal::new(d.valeur_neuf_centimes.map(euros).unwrap_or_default());
    let annee = RwSignal::new(d.annee_service.map(|a| a.to_string()).unwrap_or_default());
    let gravite = RwSignal::new(d.gravite.clone().unwrap_or_else(|| "moyen".into()));
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let proposition = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    // Le calcul ne change rien : il ne doit pas faire relire le tableau, qui effacerait la proposition.
    let lecture = Ecriture::nouveau(Callback::new(|_| {}));
    let degradation = d.nature == "degradation";
    let a_decider = gerer && matches!(d.decision.as_deref(), None | Some("recherche"));
    let a_revoir = gerer && d.contestation.is_some() && d.issue.is_none();
    let decider = move |decision: &'static str, message: &'static str| {
        Callback::new(move |_| {
            let facturer = decision == "facturer";
            let s = DecisionPerteDto {
                decision: decision.into(),
                motif: Some(motif.get_untracked()).filter(|x| !x.trim().is_empty()),
                valeur_neuf_centimes: centimes(&valeur.get_untracked()),
                annee_service: annee.get_untracked().trim().parse().ok(),
                gravite: degradation.then(|| gravite.get_untracked()),
                montant_centimes: facturer
                    .then(|| centimes(&montant.get_untracked()))
                    .flatten(),
                version,
            };
            if facturer && (s.valeur_neuf_centimes.is_none() || s.montant_centimes.is_none()) {
                erreur.set(Some(
                    "Indiquez le prix du neuf et le montant décidé.".into(),
                ));
                return;
            }
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().pertes_decider(id, &s).await?;
                Ok(message.to_string())
            })
        })
    };
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {d.contestable.then(|| view! {
                <details>
                    <summary>"Contester"</summary>
                    <ZoneTexte id=format!("per-cont-{id}") libelle="Pourquoi" valeur=motif/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let s = ContestationPerteDto { texte: motif.get_untracked(), version };
                        ecriture.lancer(async move {
                            session::client().pertes_contester(id, &s).await?;
                            Ok("Contestation envoyée.".to_string())
                        })
                    })>"Envoyer"</Bouton>
                </details>
            })}
            {a_decider.then(|| view! {
                <details>
                    <summary>"Décider"</summary>
                    <ChampTexte id=format!("per-val-{id}") libelle="Prix du neuf (€)" valeur=valeur/>
                    <ChampTexte id=format!("per-an-{id}") libelle="Année scolaire de mise en service (ex. 2025 ; vide : inconnue ou date d'achat)" valeur=annee genre="number"/>
                    {degradation.then(|| view! { <Selection id=format!("per-grav-{id}") libelle="Gravité" valeur=gravite options=options(&GRAVITES)/> })}
                    <RetourEcriture ecriture=lecture/>
                    <Bouton variante=Variante::Secondaire en_cours=lecture.en_cours on_click=Callback::new(move |_| {
                        let Some(v) = centimes(&valeur.get_untracked()) else {
                            erreur.set(Some("Indiquez le prix du neuf.".into()));
                            return;
                        };
                        let s = CalculPerteDto {
                            valeur_neuf_centimes: v,
                            annee_service: annee.get_untracked().trim().parse().ok(),
                            gravite: degradation.then(|| gravite.get_untracked()),
                        };
                        lecture.lancer(async move {
                            let p = session::client().pertes_calculer(id, &s).await?;
                            proposition.set(Some(format!("Proposition : {} € (barème {}).", euros(p.montant_centimes), p.bareme_reference)));
                            montant.set(euros(p.montant_centimes));
                            Ok("Proposition calculée.".to_string())
                        })
                    })>"Calculer au barème"</Bouton>
                    {move || proposition.get().map(|p| view! { <p role="status">{p}</p> })}
                    <ChampTexte id=format!("per-mt-{id}") libelle="Montant décidé (€)" valeur=montant/>
                    <ChampTexte id=format!("per-motif-{id}") libelle="Motif (obligatoire pour une remise)" valeur=motif/>
                    {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                    <Bouton en_cours=ecriture.en_cours on_click=decider("facturer", "Montant décidé.")>"Facturer ce montant"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=decider("remise_gracieuse", "Remise accordée.")>"Remise gracieuse"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider("recherche", "Recherche en cours.")>"Chercher encore"</Bouton>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider("retrouve", "Dossier clos : retrouvé.")>"Retrouvé"</Bouton>
                </details>
            })}
            {a_revoir.then(|| {
                let revoir = move |issue: &'static str| {
                    Callback::new(move |_| {
                        let s = RevuePerteDto {
                            issue: issue.into(),
                            reponse: motif.get_untracked(),
                            montant_centimes: centimes(&montant.get_untracked()),
                            version,
                        };
                        ecriture.lancer(async move {
                            session::client().pertes_revoir(id, &s).await?;
                            Ok("Réponse enregistrée.".to_string())
                        })
                    })
                };
                view! {
                    <details>
                        <summary>"Répondre à la contestation"</summary>
                        <ZoneTexte id=format!("per-rep-{id}") libelle="Réponse" valeur=motif/>
                        <ChampTexte id=format!("per-red-{id}") libelle="Montant réduit (€)" valeur=montant/>
                        <Bouton en_cours=ecriture.en_cours on_click=revoir("maintenue")>"Maintenir"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=revoir("reduite")>"Réduire"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=revoir("annulee")>"Annuler la somme"</Bouton>
                    </details>
                }
            })}
        </li>
    }
}

#[component]
fn Reglages(r: ReglagePertesDto, ecriture: Ecriture) -> impl IntoView {
    let jours = RwSignal::new(r.contestation_jours.to_string());
    let autre = RwSignal::new(r.autre_personne_decide);
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="pertes-reglages">
            <h2 id="pertes-reglages" class="vs-section-titre">"Réglages"</h2>
            <ChampTexte id="per-reg-jours" libelle="Délai de contestation (jours)" valeur=jours genre="number"/>
            <Case id="per-reg-autre" libelle="Une autre personne que celle qui a facturé doit juger la contestation" coche=autre/>
            <p class="texte-attenue">"Décochée, la même personne peut juger : le journal du matériel le note."</p>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(contestation_jours) = jours.get_untracked().trim().parse() else {
                    erreur.set(Some("Indiquez le délai en jours.".into()));
                    return;
                };
                erreur.set(None);
                let s = ReglagePertesDto { contestation_jours, autre_personne_decide: autre.get_untracked() };
                ecriture.lancer(async move {
                    session::client().pertes_reglage(&s).await?;
                    Ok("Réglages enregistrés.".to_string())
                })
            })>"Enregistrer les réglages"</Bouton>
        </section>
    }
}

#[component]
fn Baremes(l: Vec<BaremeSaisieDto>, ecriture: Ecriture) -> impl IntoView {
    let categorie = RwSignal::new("manuel".to_string());
    let type_decision = RwSignal::new("deliberation_ca".to_string());
    let reference = RwSignal::new(String::new());
    let decision_le = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    // Barème dégressif par défaut : il ne s'applique qu'une fois enregistré avec sa décision.
    let pct = ["100", "50", "30", "20", "25", "50", "75"].map(|v| RwSignal::new(v.to_string()));
    let libelles = [
        "Année de mise en service (%)",
        "2e année (%)",
        "3e année (%)",
        "4e année et plus (%)",
        "Dégradation légère (%)",
        "Dégradation moyenne (%)",
        "Dégradation forte (%)",
    ];
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="pertes-baremes">
            <h2 id="pertes-baremes" class="vs-section-titre">"Barèmes"</h2>
            {l.is_empty().then(|| view! { <p class="texte-attenue">"Aucun barème : rien ne peut être facturé."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {l.into_iter().map(|b| view! {
                    <li class="voy-ligne"><span>{format!("{} · {} du {} · dès le {} · {}/{}/{}/{} %",
                        b.categorie, b.reference, b.decision_le.format("%d/%m/%Y"), b.applicable_du.format("%d/%m/%Y"),
                        b.pct_annee1, b.pct_annee2, b.pct_annee3, b.pct_annee4)}</span></li>
                }).collect_view()}
            </ul>
            <details>
                <summary>"Enregistrer un barème"</summary>
                <Selection id="bar-cat" libelle="Catégorie" valeur=categorie options=options(&CATEGORIES)/>
                <Selection id="bar-type" libelle="Décidé par" valeur=type_decision options=options(&[("deliberation_ca", "Délibération du conseil"), ("decision_organisme", "Décision de l'organisme")])/>
                <ChampTexte id="bar-ref" libelle="Référence" valeur=reference/>
                <ChampTexte id="bar-le" libelle="Date de la décision" valeur=decision_le genre="date"/>
                <ChampTexte id="bar-du" libelle="Applicable à partir du" valeur=du genre="date"/>
                {pct.into_iter().zip(libelles).enumerate().map(|(i, (v, lib))| view! {
                    <ChampTexte id=format!("bar-pct-{i}") libelle=lib valeur=v genre="number"/>
                }).collect_view()}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let v: Vec<i16> = pct.iter().filter_map(|s| s.get_untracked().trim().parse().ok()).collect();
                    let (Ok(le), Ok(a_partir), &[p1, p2, p3, p4, l1, l2, l3]) =
                        (decision_le.get_untracked().parse(), du.get_untracked().parse(), v.as_slice()) else {
                        erreur.set(Some("Complétez les dates et les pourcentages.".into()));
                        return;
                    };
                    erreur.set(None);
                    let s = BaremeSaisieDto {
                        categorie: categorie.get_untracked(),
                        decision_type: type_decision.get_untracked(),
                        reference: reference.get_untracked(),
                        decision_le: le,
                        applicable_du: a_partir,
                        pct_annee1: p1,
                        pct_annee2: p2,
                        pct_annee3: p3,
                        pct_annee4: p4,
                        pct_leger: l1,
                        pct_moyen: l2,
                        pct_fort: l3,
                    };
                    ecriture.lancer(async move {
                        session::client().pertes_bareme(&s).await?;
                        Ok("Barème enregistré.".to_string())
                    })
                })>"Enregistrer"</Bouton>
            </details>
        </section>
    }
}
