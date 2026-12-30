//! Pilotage sans nom de la discipline (socle 13, lot D10b) : bilan au conseil d'administration, indicateurs, registre
//! anonymisé des sanctions, bilan des situations de harcèlement, signalements externes tracés et rappels « Faits
//! établissement » ; synthèse de la vie scolaire d'un élève pour le conseil de classe.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Pilotage (5 sections) | `/web/discipline/pilotage` | `discipline.pilotage.lire` (administrateur, direction) |
//! | Synthèse du conseil de classe | `/web/discipline/eleves/:id/synthese` | qui voit la vie scolaire de l'élève |
//!
//! Règles d'écran : le pilotage est **sans nom** et sous **secret statistique** : une case de 1 à 4 est masquée par le
//! serveur et l'écran n'affiche jamais un chiffre à sa place (« masqué »). ScolIA **trace** un signalement externe, il
//! ne l'envoie jamais ; seule une référence d'une ligne, sans texte, est gardée. La synthèse du conseil ne porte aucun
//! texte : des comptes et les sanctions non effacées. Chaque lecture est journalisée par le serveur.

use ent_types::discipline_d10::{
    BilanCaDto, BilanHarcelementDto, CaseDto, IndicateursDto, LigneRegistreDto, SyntheseConseilDto,
    DESTINATAIRES, OBJETS_SIGNALEMENT,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, OptionSegment,
    Segmente, Selection, Squelette, Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele_d10::{
    annees_proposees, corps_signalement, libelle_destinataire, libelle_objet_signalement,
    libelle_sursis, options, periode_depuis_la_rentree, periode_saisie, serie_toute_masquee,
    texte_case, EXPLICATION_SECRET,
};
use super::vigilance::charger_noms_eleves;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

const SECTIONS: [(&str, &str); 5] = [
    ("bilan", "Bilan au conseil d'administration"),
    ("indicateurs", "Indicateurs"),
    ("registre", "Registre des sanctions"),
    ("harcelement", "Harcèlement"),
    ("signalements", "Signalements externes"),
];

fn n(v: Option<i64>) -> String {
    texte_case(v)
}

#[component]
pub fn PagePilotage() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("bilan".to_string());
    let autorise = move || moteur.get().a("discipline.pilotage.lire");
    view! {
        <Title text="Pilotage de la discipline"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Pilotage de la discipline".to_string()
            sous_titre="Des chiffres sans nom, sous secret statistique, pour la direction et le conseil d'administration.".to_string()
        >
            <LienBouton href="/web/discipline/vigilance" variante=Variante::Secondaire>"Vigilance"</LienBouton>
        </EnTetePage>
        {move || if autorise() {
            let opts: Vec<OptionSegment> = SECTIONS.iter().map(|(c, l)| OptionSegment::new(*c, *l)).collect();
            view! {
                <Segmente nom="dis-pil-section" legende="Section" options=opts valeur=section/>
                <p class="texte-attenue">{EXPLICATION_SECRET}</p>
                {move || moteur.get().a("discipline.exporter").then(|| view! { <ExportNominatif/> })}
                {move || match section.get().as_str() {
                    "indicateurs" => view! { <SectionIndicateurs/> }.into_any(),
                    "registre" => view! { <SectionRegistre/> }.into_any(),
                    "harcelement" => view! { <SectionHarcelement/> }.into_any(),
                    "signalements" => view! { <SectionSignalements/> }.into_any(),
                    _ => view! { <SectionBilan/> }.into_any(),
                }}
            }.into_any()
        } else {
            view! { <Squelette lignes=3 libelle="Chargement du pilotage…"/> }.into_any()
        }}
    }
}

// ═══════════════════════════════ Export nominatif ═══════════════════════════════

/// Liste nominative des punitions (DIS-263) : montrée à qui en a le droit, attribué par la direction.
#[component]
fn ExportNominatif() -> impl IntoView {
    let du = RwSignal::new(aujourdhui().format("%Y-%m-01").to_string());
    let au = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let exporter = move |_| match (du.get_untracked().parse(), au.get_untracked().parse()) {
        (Ok(d), Ok(a)) => ecriture.lancer(async move {
            let octets = session::client().punitions_export(d, a).await?;
            crate::noyau::telechargement::enregistrer_telechargement(
                "punitions.csv",
                "text/csv",
                &octets,
            )
            .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Liste exportée.".to_string())
        }),
        _ => ecriture.lancer(async {
            Err(ent_web_api::ApiError::Invalide(
                "Dates à compléter.".to_string(),
            ))
        }),
    };
    view! {
        <details class="ra-section">
            <summary>"Liste nominative des punitions (fichier tracé)"</summary>
            <p class="texte-attenue">"Chaque export est journalisé, ligne par ligne."</p>
            <label>"Du" <input type="date" class="ui-champ__controle" prop:value=move || du.get()
                on:input=move |ev| du.set(event_target_value(&ev))/></label>
            <label>"Au" <input type="date" class="ui-champ__controle" prop:value=move || au.get()
                on:input=move |ev| au.set(event_target_value(&ev))/></label>
            <Bouton on_click=Callback::new(exporter)>"Exporter"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}

// ═══════════════════════════ Cases sous secret statistique ═══════════════════════════

#[component]
fn TableCases(titre: &'static str, cases: Vec<CaseDto>) -> impl IntoView {
    let masquee = serie_toute_masquee(&cases.iter().map(|c| c.n).collect::<Vec<_>>());
    view! {
        <h3 class="dis-titre-section">{titre}</h3>
        {cases.is_empty().then(|| view! { <p class="texte-attenue">"Aucune donnée sur cette période."</p> })}
        {masquee.then(|| view! { <p class="texte-attenue">"Toutes les cases de cette série sont masquées (secret statistique)."</p> })}
        {(!cases.is_empty()).then(|| view! {
            <table class="ui-tableau">
                <caption class="ui-sr">{titre}</caption>
                <thead>
                    <tr><th scope="col">"Catégorie"</th><th scope="col">"Nombre"</th></tr>
                </thead>
                <tbody>
                    {cases.into_iter().map(|c| view! {
                        <tr><th scope="row">{c.libelle}</th><td>{n(c.n)}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
        })}
    }
}

fn stat(libelle: &'static str, v: Option<i64>) -> impl IntoView {
    view! { <Statistique libelle=libelle valeur=n(v)/> }
}

// ═══════════════════════════════════ Bilan au CA ═══════════════════════════════════

#[component]
fn SectionBilan() -> impl IntoView {
    let annees = annees_proposees(aujourdhui());
    let annee = RwSignal::new(annees[0].0.clone());
    let bilan = LocalResource::new(move || {
        let a = annee.get().parse::<i32>().ok();
        async move { session::client().pilotage_bilan_ca(a).await }
    });
    view! {
        <h2 class="dis-titre-section">"Bilan annuel au conseil d'administration"</h2>
        <Selection id="pil-annee-bilan" libelle="Année scolaire".to_string() valeur=annee options=annees/>
        {move || match bilan.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du bilan…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/>
            }.into_any(),
            Some(Ok(b)) => view! { <CorpsBilan b=b/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsBilan(b: BilanCaDto) -> impl IntoView {
    view! {
        <p class="texte-attenue">{format!("Du {} au {}.", date_longue(b.du), date_longue(b.au))}</p>
        <div class="dis-stats">
            {stat("Sanctions", b.sanctions)}
            {stat("Conseils de discipline tenus", b.conseils_tenus)}
            {stat("Demandes écrites de saisine", b.demandes_saisine)}
            {stat("Saisines accordées", b.saisines_accordees)}
            {stat("Saisines refusées", b.saisines_refusees)}
            {stat("Saisines en attente", b.saisines_en_attente)}
            {stat("Punitions", b.punitions)}
            {stat("Exclusions de cours", b.exclusions_cours)}
            {stat("Mesures conservatoires", b.mesures_conservatoires)}
        </div>
        <TableCases titre="Sanctions par catégorie" cases=b.sanctions_par_categorie/>
    }
}

// ═══════════════════════════════════ Indicateurs ═══════════════════════════════════

#[component]
fn SectionIndicateurs() -> impl IntoView {
    let (debut, fin) = periode_depuis_la_rentree(aujourdhui());
    let du = RwSignal::new(debut.format("%Y-%m-%d").to_string());
    let au = RwSignal::new(fin.format("%Y-%m-%d").to_string());
    let periode = RwSignal::new((du.get_untracked(), au.get_untracked()));
    let erreur = RwSignal::new(None::<String>);
    let appliquer = move |_| match periode_saisie(&du.get(), &au.get()) {
        Ok(p) => {
            erreur.set(None);
            periode.set(p);
        }
        Err(m) => erreur.set(Some(m.to_string())),
    };
    let indicateurs = LocalResource::new(move || {
        let (d, a) = periode.get();
        async move { session::client().pilotage_indicateurs(&d, &a).await }
    });
    view! {
        <h2 class="dis-titre-section">"Indicateurs sans nom"</h2>
        <div class="dis-ligne">
            <ChampTexte id="pil-du" libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="pil-au" libelle="Au".to_string() valeur=au genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(appliquer)>"Afficher"</Bouton>
        </div>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match indicateurs.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des indicateurs…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| indicateurs.refetch())/>
            }.into_any(),
            Some(Ok(i)) => view! { <CorpsIndicateurs i=i/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsIndicateurs(i: IndicateursDto) -> impl IntoView {
    view! {
        <p class="texte-attenue">{format!("Du {} au {}. Jamais par professeur.", date_longue(i.du), date_longue(i.au))}</p>
        <TableCases titre="Incidents par mois" cases=i.incidents_par_mois/>
        <TableCases titre="Incidents par lieu" cases=i.incidents_par_lieu/>
        <TableCases titre="Incidents par gravité" cases=i.incidents_par_gravite/>
        <TableCases titre="Punitions par nature" cases=i.punitions_par_nature/>
        <TableCases titre="Exclusions de cours par mois" cases=i.exclusions_cours_par_mois/>
        <TableCases titre="Sanctions par catégorie" cases=i.sanctions_par_categorie/>
    }
}

// ═══════════════════════════════════ Registre ═══════════════════════════════════

#[component]
fn SectionRegistre() -> impl IntoView {
    let annees = annees_proposees(aujourdhui());
    let annee = RwSignal::new(annees[0].0.clone());
    let registre = LocalResource::new(move || {
        let a = annee.get().parse::<i32>().ok();
        async move { session::client().pilotage_registre(a).await }
    });
    view! {
        <h2 class="dis-titre-section">"Registre anonymisé des sanctions"</h2>
        <p class="texte-attenue">"Date, catégorie, durée et suites, par année scolaire : ni nom ni numéro d'élève."</p>
        <Selection id="pil-annee-registre" libelle="Année scolaire".to_string() valeur=annee options=annees/>
        {move || match registre.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune sanction" message="Aucune sanction n'a été prononcée cette année scolaire."/>
            }.into_any(),
            Some(Ok(l)) => view! { <TableRegistre lignes=l/> }.into_any(),
        }}
    }
}

#[component]
fn TableRegistre(lignes: Vec<LigneRegistreDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Registre des sanctions : date, catégorie, durée, sursis, instance, faits"</caption>
            <thead>
                <tr>
                    <th scope="col">"Décision"</th>
                    <th scope="col">"Sanction"</th>
                    <th scope="col">"Durée"</th>
                    <th scope="col">"Sursis"</th>
                    <th scope="col">"Faits"</th>
                    <th scope="col">"Suites"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|l| {
                    let duree = l.duree_jours.map_or_else(|| "—".to_string(), |d| format!("{d} j"));
                    let sursis = match (&l.sursis, l.sursis_jours) {
                        (Some(s), Some(j)) => format!("{} ({j} j)", libelle_sursis(s)),
                        (Some(s), None) => libelle_sursis(s),
                        _ => "—".to_string(),
                    };
                    let libelle = if l.libelle.is_empty() { l.categorie.clone() } else { l.libelle.clone() };
                    view! {
                        <tr>
                            <th scope="row">{date_longue(l.decision_le)}</th>
                            <td>{libelle}</td>
                            <td>{duree}</td>
                            <td>{sursis}</td>
                            <td>{l.faits.clone().unwrap_or_else(|| "—".to_string())}</td>
                            <td>
                                {l.recours.then(|| view! { <Badge libelle="Recours" ton=TonEtat::Info/> })}
                                {l.annulee.then(|| view! { <Badge libelle="Annulée" ton=TonEtat::Avertissement/> })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ Harcèlement ═══════════════════════════════════

#[component]
fn SectionHarcelement() -> impl IntoView {
    let annees = annees_proposees(aujourdhui());
    let annee = RwSignal::new(annees[0].0.clone());
    let bilan = LocalResource::new(move || {
        let a = annee.get().parse::<i32>().ok();
        async move { session::client().pilotage_harcelement(a).await }
    });
    view! {
        <h2 class="dis-titre-section">"Bilan des situations de harcèlement"</h2>
        <Selection id="pil-annee-harcelement" libelle="Année scolaire".to_string() valeur=annee options=annees/>
        {move || match bilan.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du bilan du harcèlement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| bilan.refetch())/>
            }.into_any(),
            Some(Ok(b)) => view! { <CorpsHarcelement b=b/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsHarcelement(b: BilanHarcelementDto) -> impl IntoView {
    view! {
        <div class="dis-stats">
            {stat("Signalements", b.signalements)}
            {stat("Signalements non fondés", b.signalements_non_fondes)}
            {stat("Situations", b.situations)}
            {stat("Situations en cours", b.situations_en_cours)}
            {stat("Faits établis", b.faits_etablis)}
            {stat("Transmissions", b.transmissions)}
        </div>
        <TableCases titre="Situations par nature" cases=b.situations_par_nature/>
        <TableCases titre="Situations par issue" cases=b.situations_par_issue/>
    }
}

// ═══════════════════════════════ Signalements externes ═══════════════════════════════

#[component]
fn SectionSignalements() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let rappels = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().signalements_rappels().await }
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().signalements_externes().await }
    });
    let destinataire = RwSignal::new(String::new());
    let objet = RwSignal::new("aucun".to_string());
    let objet_id = RwSignal::new(String::new());
    let le = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let reference = RwSignal::new(String::new());
    let mut dest = vec![(String::new(), "Choisir…".to_string())];
    dest.extend(options(&DESTINATAIRES));
    let tracer = move |_| {
        let id = Uuid::parse_str(objet_id.get().trim()).ok();
        match corps_signalement(
            &destinataire.get(),
            &objet.get(),
            id,
            &le.get(),
            &reference.get(),
            aujourdhui(),
        ) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .signalement_externe_tracer(&corps)
                    .await
                    .map(|_| "Signalement tracé.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <h2 class="dis-titre-section">"Signalements externes"</h2>
        <Alerte niveau=Niveau::Info titre="ScolIA trace un signalement, il ne l'envoie jamais.".to_string()>
            "Faites d'abord le signalement auprès de son destinataire, puis gardez ici la date et la référence (numéro de plateforme, de procès-verbal), sans aucun texte."
        </Alerte>
        <RetourEcriture ecriture=ecriture/>
        <h3 class="dis-titre-section">"Rappels « Faits établissement »"</h3>
        {move || match rappels.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des rappels…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rappels.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue">"Aucun incident grave des 30 derniers jours n'attend de signalement."</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|r| view! {
                        <li class="dis-personne">
                            <p>
                                <strong><a href=format!("/web/discipline/incidents/{}", r.incident_id)>{r.numero.clone()}</a></strong>
                                " "<Badge libelle="Signalement à tracer" ton=TonEtat::Mal/>
                            </p>
                            <p>{format!("Survenu le {}, lieu : {}.", date_heure_paris(r.survenu_le), r.lieu_type)}</p>
                            {r.categories.clone().map(|c| view! { <p class="texte-attenue">{format!("Catégories à reporter : {c}.")}</p> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <h3 class="dis-titre-section">"Signalements tracés"</h3>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des signalements…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue">"Aucun signalement tracé."</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau dis-tableau">
                    <caption class="ui-sr">"Signalements externes tracés : date, destinataire, objet, référence"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Date"</th>
                            <th scope="col">"Destinataire"</th>
                            <th scope="col">"Objet"</th>
                            <th scope="col">"Référence"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|s| view! {
                            <tr>
                                <th scope="row">{date_longue(s.signale_le)}</th>
                                <td>{libelle_destinataire(&s.destinataire)}</td>
                                <td>{libelle_objet_signalement(&s.objet_type)}</td>
                                <td>{s.reference.clone().unwrap_or_else(|| "—".to_string())}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
        <h3 class="dis-titre-section">"Tracer un signalement"</h3>
        <p class="texte-attenue">"Réservé au chef d'établissement ; un ajout ne se modifie pas."</p>
        <Selection id="sig-destinataire" libelle="Fait à".to_string() valeur=destinataire options=dest requis=true/>
        <Selection id="sig-objet" libelle="Objet".to_string() valeur=objet options=options(&OBJETS_SIGNALEMENT)/>
        <ChampTexte id="sig-objet-id" libelle="Identifiant de l'incident ou de la situation".to_string() valeur=objet_id
            aide="Seulement si l'objet est un incident ou une situation : copiez l'identifiant de l'adresse de sa fiche.".to_string()/>
        <ChampTexte id="sig-date" libelle="Date du signalement".to_string() valeur=le genre="date" requis=true/>
        <ChampTexte id="sig-reference" libelle="Référence (80 caractères, sans texte)".to_string() valeur=reference/>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(tracer)>"Tracer le signalement"</Bouton>
        </div>
    }
}

// ═══════════════════════════ Synthèse du conseil de classe ═══════════════════════════

#[component]
pub fn PageSyntheseConseil() -> impl IntoView {
    let params = use_params_map();
    let eleve = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let (debut, fin) = periode_depuis_la_rentree(aujourdhui());
    let du = RwSignal::new(debut.format("%Y-%m-%d").to_string());
    let au = RwSignal::new(fin.format("%Y-%m-%d").to_string());
    let periode = RwSignal::new((du.get_untracked(), au.get_untracked()));
    let erreur = RwSignal::new(None::<String>);
    let appliquer = move |_| match periode_saisie(&du.get(), &au.get()) {
        Ok(p) => {
            erreur.set(None);
            periode.set(p);
        }
        Err(m) => erreur.set(Some(m.to_string())),
    };
    let synthese = LocalResource::new(move || {
        let (d, a) = periode.get();
        let id = eleve();
        async move {
            match id {
                Some(id) => {
                    let s = session::client()
                        .vigilance_synthese_conseil(id, &d, &a)
                        .await?;
                    let noms = charger_noms_eleves(vec![id]).await;
                    Ok(Some((s, noms.nom(id))))
                }
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Synthèse pour le conseil de classe"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Synthèse pour le conseil de classe".to_string()
            sous_titre="Des comptes et les sanctions non effacées : aucun texte. Cette lecture est enregistrée.".to_string()
        />
        <div class="dis-ligne">
            <ChampTexte id="syn-du" libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="syn-au" libelle="Au".to_string() valeur=au genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(appliquer)>"Afficher"</Bouton>
        </div>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match synthese.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la synthèse…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| synthese.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Élève introuvable" message="Ce lien ne désigne aucun élève."/>
            }.into_any(),
            Some(Ok(Some((s, nom)))) => view! { <CorpsSynthese s=s nom=nom/> }.into_any(),
        }}
    }
}

#[component]
fn CorpsSynthese(s: SyntheseConseilDto, nom: String) -> impl IntoView {
    let lien = super::modele_d10::lien_eleve(s.eleve_id);
    view! {
        <h2 class="dis-titre-section"><a href=lien>{nom}</a></h2>
        <p class="texte-attenue">{format!("Du {} au {}.", date_longue(s.du), date_longue(s.au))}</p>
        <div class="dis-stats">
            <Statistique libelle="Exclusions de cours" valeur=s.exclusions_cours.to_string()/>
            <Statistique libelle="Retenues faites" valeur=s.retenues_faites.to_string()/>
            <Statistique libelle="Retenues manquées" valeur=s.retenues_manquees.to_string()/>
            <Statistique libelle="Observations positives" valeur=s.observations_positives.to_string()/>
            <Statistique libelle="Observations négatives" valeur=s.observations_negatives.to_string()/>
            <Statistique libelle="Mesures éducatives en cours" valeur=s.mesures_en_cours.to_string()/>
        </div>
        {s.suivi_educatif_en_cours.then(|| view! { <p><Badge libelle="Suivi éducatif en cours" ton=TonEtat::Info/></p> })}
        <h3 class="dis-titre-section">"Punitions par nature"</h3>
        {s.punitions.is_empty().then(|| view! { <p class="texte-attenue">"Aucune punition sur la période."</p> })}
        <ul>
            {s.punitions.into_iter().map(|p| view! { <li>{format!("{} : {}", p.libelle, p.n)}</li> }).collect_view()}
        </ul>
        <h3 class="dis-titre-section">"Sanctions non effacées"</h3>
        {s.sanctions.is_empty().then(|| view! { <p class="texte-attenue">"Aucune sanction non effacée."</p> })}
        <ul>
            {s.sanctions.into_iter().map(|x| {
                let libelle = if x.libelle.is_empty() { x.categorie.clone() } else { x.libelle.clone() };
                let sursis = x.sursis.as_deref().filter(|c| *c != "aucun").map(libelle_sursis);
                view! {
                    <li>
                        {format!("{} — {}", libelle, date_longue(x.decision_le))}
                        {sursis.map(|s| format!(" ({s})"))}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}
