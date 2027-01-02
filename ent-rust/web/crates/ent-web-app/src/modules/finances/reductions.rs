//! Réductions (socle 24, F8) : `/web/comptabilite/reductions`. Fratrie (par rang), personnel et autres (par élève).
//! Le serveur reste l'autorité : taux, rang, catégories et droit `facturation.gerer`. Le taux se saisit en
//! pourcentage et part en points de base (centièmes de pour cent) pour ne jamais passer par un nombre approché.

use ent_types::finances::{EcheancierTypeDto, ReductionBody, ReductionDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::annee_valide;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::finances_comptes::modele::annee_scolaire_de;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) const NATURES: [(&str, &str); 3] = [
    ("fratrie", "Fratrie (selon le rang de l'enfant)"),
    ("personnel", "Enfant de personnel"),
    ("autre", "Autre (accordée élève par élève)"),
];

pub(crate) const CATEGORIES: [(&str, &str); 6] = [
    ("toutes", "Toutes les catégories"),
    ("scolarite", "Scolarité"),
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("activite", "Activités"),
    ("frais", "Frais"),
];

/// Codes attendus par le serveur : « toutes » est un raccourci de l'écran, il part en toutes lettres.
pub(crate) fn categories_pour_serveur(choix: &str) -> Vec<String> {
    if choix != "toutes" {
        return vec![choix.to_string()];
    }
    CATEGORIES
        .iter()
        .filter(|c| c.0 != "toutes")
        .map(|c| c.0.to_string())
        .collect()
}

pub(crate) fn libelle_categories(codes: &[String]) -> String {
    if codes.len() == CATEGORIES.len() - 1 {
        return CATEGORIES[0].1.to_string();
    }
    codes
        .iter()
        .map(|c| {
            CATEGORIES
                .iter()
                .find(|x| x.0 == c)
                .map_or(c.as_str(), |x| x.1)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn libelle_nature(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|n| n.0 == code)
        .map_or("Autre", |n| n.1)
}

/// Points de base depuis un pourcentage saisi (`10`, `7,5`, `12.25`) ; 0,01 % à 100 % seulement.
pub(crate) fn bps_depuis_pourcentage(s: &str) -> Result<i32, String> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '%')
        .map(|c| if c == '.' { ',' } else { c })
        .collect();
    if t.is_empty() {
        return Err("Taux obligatoire.".into());
    }
    let (ent, dec) = t.split_once(',').unwrap_or((t.as_str(), ""));
    if dec.len() > 2
        || !ent.chars().all(|c| c.is_ascii_digit())
        || !dec.chars().all(|c| c.is_ascii_digit())
        || ent.is_empty()
    {
        return Err("Taux invalide : au plus deux décimales (ex. 7,5).".into());
    }
    let hors_bornes = || "Le taux est compris entre 0,01 % et 100 %.".to_string();
    let e: i32 = ent.parse().map_err(|_| hors_bornes())?;
    let d: i32 = format!("{dec:0<2}").parse().unwrap_or(0);
    // Le nombre saisi peut être très grand : aucun calcul qui déborde.
    e.checked_mul(100)
        .and_then(|x| x.checked_add(d))
        .filter(|b| (1..=10_000).contains(b))
        .ok_or_else(hors_bornes)
}

pub(crate) fn phrase_taux(bps: i32) -> String {
    if bps % 100 == 0 {
        format!("{} %", bps / 100)
    } else {
        format!("{},{:02} %", bps / 100, bps % 100)
    }
}

/// Ce que le serveur accorde ici, action par action (`facturation.gerer` n'en donne aucune à lui seul).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DroitsReductions {
    /// Créer une réduction (`facturation.tarifs`).
    pub creer: bool,
    /// Créer une réduction fratrie, qui s'applique d'elle-même à toutes les familles (`facturation.voter`).
    pub fratrie: bool,
    /// Accorder une réduction à un élève (`facturation.reductions`).
    pub accorder: bool,
    /// Fixer l'échéancier de l'année (`facturation.parametrer`).
    pub echeancier: bool,
}

impl DroitsReductions {
    pub(crate) fn lire(m: &DroitsMoteur) -> Self {
        let creer = m.a_etablissement("facturation.tarifs");
        Self {
            creer,
            fratrie: creer && m.a_etablissement("facturation.voter"),
            accorder: m.a_etablissement("facturation.reductions"),
            echeancier: m.a_etablissement("facturation.parametrer"),
        }
    }
}

#[component]
pub fn PageReductions() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Réductions"/>
        <EnTetePage titre="Réductions" sous_titre="Fratrie, personnel et autres : taux, rang et élèves bénéficiaires.".to_string()/>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => {
                view! { <AccesRefuse message="Les réductions ne sont pas ouvertes à votre profil."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Corps droits=DroitsReductions::lire(&moteur.get())/> }.into_any(),
        }}
    }
}

#[component]
fn Corps(droits: DroitsReductions) -> impl IntoView {
    // L'année en cours est déjà remplie et affichée : on ne la retape pas à chaque visite.
    let courante = annee_scolaire_de(crate::noyau::temps::aujourdhui());
    let annee = RwSignal::new(courante.clone());
    let charge = RwSignal::new(Some(courante));
    let liste = LocalResource::new(move || {
        let a = charge.get();
        async move {
            match a {
                Some(a) => session::client().reductions(&a).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="red-annee" libelle="Année scolaire (ex. 2026-2027)" valeur=annee requis=true/>
        <Bouton
            variante=Variante::Secondaire
            libelle_accessible="Afficher les réductions de cette année".to_string()
            on_click=Callback::new(move |_| {
                let a = annee.get_untracked().trim().to_string();
                if !annee_valide(&a) {
                    ecriture.erreur.set(Some("Année scolaire au format 2026-2027.".into()));
                    return;
                }
                ecriture.erreur.set(None);
                charge.set(Some(a));
            })
        >
            "Afficher"
        </Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez une année scolaire."</p> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune réduction" message="Aucune réduction n'est définie pour cette année."/> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="fin-liste">
                    {l.into_iter().map(|r| view! { <CarteReduction r=r accorder=droits.accorder ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        {droits.creer.then(|| view! { <Creation annee=annee fratrie=droits.fratrie ecriture=ecriture/> })}
        <Echeancier annee=annee gerer=droits.echeancier ecriture=ecriture/>
    }
}

/// Dates saisies (une par ligne ou séparées par des virgules ou points-virgules), au format AAAA-MM-JJ : triées,
/// sans doublon, 1 à 24 dates (maximum du serveur). Refus clair sinon ; les règles de fond (dans l'année, écart) restent au serveur.
pub(crate) fn dates_depuis_saisie(s: &str) -> Result<Vec<chrono::NaiveDate>, String> {
    let mut v = Vec::new();
    for morceau in s.split(['\n', ',', ';']) {
        let t = morceau.trim();
        if t.is_empty() {
            continue;
        }
        let d = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d")
            .map_err(|_| format!("Date invalide : « {t} » (format 2026-09-05)."))?;
        v.push(d);
    }
    v.sort();
    v.dedup();
    if v.is_empty() || v.len() > 24 {
        return Err("Indiquez de 1 à 24 dates d'échéance.".into());
    }
    Ok(v)
}

/// Échéancier de rentrée : les dates d'échéance proposées aux familles pour l'année choisie plus haut.
#[component]
fn Echeancier(annee: RwSignal<String>, gerer: bool, ecriture: Ecriture) -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let lu = RwSignal::new(None::<EcheancierTypeDto>);
    view! {
        <h2 class="vs-section-titre">"Échéancier de rentrée"</h2>
        <p class="voy-note">"Dates auxquelles les factures annuelles sont échelonnées. Sans saisie pour l'année, celles de l'année précédente sont reprises."</p>
        <Bouton
            variante=Variante::Secondaire
            en_cours=ecriture.en_cours
            libelle_accessible="Afficher l'échéancier de l'année".to_string()
            on_click=Callback::new(move |_| {
                let a = annee.get_untracked().trim().to_string();
                if !annee_valide(&a) {
                    ecriture.erreur.set(Some("Renseignez l'année scolaire (2026-2027).".into()));
                    return;
                }
                leptos::task::spawn_local(async move {
                    match session::client().echeancier_type(&a).await {
                        Ok(e) => {
                            saisie.set(e.dates.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect::<Vec<_>>().join("\n"));
                            lu.set(Some(e));
                        }
                        Err(e) => ecriture.erreur.set(Some(e.message_utilisateur())),
                    }
                });
            })
        >
            "Afficher l'échéancier"
        </Bouton>
        {move || lu.get().filter(|e| e.repris).map(|_| view! {
            <p class="texte-attenue">"Dates reprises de l'année précédente : enregistrez-les pour les confirmer."</p>
        })}
        {move || lu.get().map(|e| view! {
            <ZoneTexte id="red-echeancier" libelle=format!("Dates d'échéance {} (une par ligne, AAAA-MM-JJ)", e.annee_scolaire) valeur=saisie/>
        })}
        {move || (gerer && lu.get().is_some()).then(|| view! {
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                libelle_accessible="Enregistrer l'échéancier".to_string()
                on_click=Callback::new(move |_| {
                    let dates = match dates_depuis_saisie(&saisie.get_untracked()) {
                        Ok(d) => d,
                        Err(m) => { ecriture.erreur.set(Some(m)); return; }
                    };
                    // L'année des dates affichées, même si le champ du haut a changé depuis.
                    let Some(a) = lu.with_untracked(|l| l.as_ref().map(|e| e.annee_scolaire.clone())) else { return };
                    let corps = EcheancierTypeDto { annee_scolaire: a, dates, repris: false };
                    ecriture.lancer(async move {
                        let e = session::client().poser_echeancier_type(&corps).await?;
                        lu.set(Some(e));
                        Ok("Échéancier enregistré.".to_string())
                    });
                })
            >
                "Enregistrer l'échéancier"
            </Bouton>
        })}
    }
}

fn date_saisie(s: RwSignal<String>) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(&s.get_untracked(), "%Y-%m-%d").ok()
}

#[component]
fn CarteReduction(r: ReductionDto, accorder: bool, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let par_eleve = r.nature != "fratrie";
    let choix = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    view! {
        <li class="fin-carte">
            <strong>{format!("{} · {}", r.code, r.libelle)}</strong>
            " "
            <Badge libelle=r.montant_centimes.map_or_else(|| phrase_taux(r.taux_bps), |m| format!("{} par an", super::modele::euros(m))) ton=TonEtat::Neutre/>
            <p class="texte-attenue">
                {libelle_nature(&r.nature)}
                {r.rang_min.map(|n| format!(" · à partir du rang {n}")).unwrap_or_default()}
                {if r.categories.is_empty() { String::new() } else { format!(" · {}", libelle_categories(&r.categories)) }}
            </p>
            {par_eleve.then(|| view! { <p>{format!("{} élève(s) bénéficiaire(s).", r.eleves.len())}</p> })}
            {(par_eleve && !r.beneficiaires.is_empty()).then(|| view! {
                <ul class="voy-liste voy-liste--simple" aria-label="Bénéficiaires">
                    {r.beneficiaires.iter().map(|b| {
                        let (eid, nom) = (b.eleve_id, b.nom.clone());
                        view! {
                            <li class="voy-ligne">
                                <span>{format!("{}{}", b.nom, phrase_periode(b.du, b.au))}</span>
                                {accorder.then(|| view! {
                                    <Bouton variante=Variante::Secondaire
                                        libelle_accessible=format!("Choisir {nom} pour retirer ou dater le retrait")
                                        on_click=Callback::new({ let nom = nom.clone(); move |_| choix.set(Some((eid, nom.clone()))) })>
                                        "Choisir"
                                    </Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {(accorder && par_eleve).then(|| view! {
                <RechercheEleve
                    id=format!("red-eleve-{id}")
                    libelle="Accorder à un élève"
                    action="Accorder à"
                    on_choisir=Callback::new(move |c| choix.set(Some(c)))
                />
                <label class="ui-champ__libelle" for=format!("red-du-{id}")>"À partir du (facultatif)"</label>
                <input id=format!("red-du-{id}") class="ui-champ__controle" type="date" prop:value=move || du.get() on:input=move |e| du.set(event_target_value(&e))/>
                <label class="ui-champ__libelle" for=format!("red-au-{id}")>"Jusqu'au (facultatif ; sert aussi de dernier jour au retrait)"</label>
                <input id=format!("red-au-{id}") class="ui-champ__controle" type="date" prop:value=move || au.get() on:input=move |e| au.set(event_target_value(&e))/>
                {move || choix.get().map(|(eid, nom)| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours
                        libelle_accessible=format!("Accorder la réduction à {nom}")
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().accorder_reduction(id, eid, date_saisie(du), date_saisie(au)).await?;
                                Ok("Réduction accordée ; elle s'applique à la prochaine facturation.".to_string())
                            });
                        })>
                        {format!("Accorder à {nom}")}
                    </Bouton>
                })}
                {move || choix.get().map(|(eid, nom)| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                        libelle_accessible=format!("Retirer la réduction à {nom}")
                        on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().retirer_reduction(id, eid, date_saisie(au)).await?;
                                Ok("Réduction retirée ; les brouillons sont corrigés, les pièces émises restent.".to_string())
                            });
                        })>
                        {format!("Retirer à {nom}")}
                    </Bouton>
                })}
            })}
        </li>
    }
}

#[component]
fn Creation(annee: RwSignal<String>, fratrie: bool, ecriture: Ecriture) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new(if fratrie { "fratrie" } else { "personnel" }.to_string());
    let rang = RwSignal::new("2".to_string());
    let taux = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let categorie = RwSignal::new("scolarite".to_string());
    let choix_natures: Vec<(String, String)> = NATURES
        .iter()
        .filter(|n| fratrie || n.0 != "fratrie")
        .map(|n| (n.0.to_string(), n.1.to_string()))
        .collect();
    let choix_categories: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|n| (n.0.to_string(), n.1.to_string()))
        .collect();
    view! {
        <h2 class="vs-section-titre">"Créer une réduction"</h2>
        <ChampTexte id="red-code" libelle="Code" valeur=code requis=true/>
        <ChampTexte id="red-libelle" libelle="Libellé" valeur=libelle requis=true/>
        <Selection id="red-nature" libelle="Nature" valeur=nature options=choix_natures/>
        {move || (nature.get() == "fratrie").then(|| view! {
            <ChampTexte id="red-rang" libelle="Rang minimal de l'enfant (2 à 20)" valeur=rang genre="number"/>
        })}
        <ChampTexte id="red-taux" libelle="Taux en % (ex. 10 ou 7,5)" valeur=taux inputmode="decimal"/>
        <ChampTexte id="red-montant" libelle="Ou montant par an, en euros (à la place du taux)" valeur=montant inputmode="decimal"/>
        <Selection id="red-cat" libelle="Catégorie concernée" valeur=categorie options=choix_categories/>
        <Bouton
            variante=Variante::Primaire
            en_cours=ecriture.en_cours
            libelle_accessible="Créer la réduction".to_string()
            on_click=Callback::new(move |_| {
                let a = annee.get_untracked().trim().to_string();
                if !annee_valide(&a) {
                    ecriture.erreur.set(Some("Renseignez d'abord l'année scolaire (2026-2027).".into()));
                    return;
                }
                let saisie = montant.get_untracked();
                let (bps, centimes) = if saisie.trim().is_empty() {
                    match bps_depuis_pourcentage(&taux.get_untracked()) {
                        Ok(b) => (b, None),
                        Err(m) => { ecriture.erreur.set(Some(m)); return; }
                    }
                } else {
                    match saisie.trim().replace(',', ".").parse::<f64>() {
                        Ok(v) if (0.01..=100_000.0).contains(&v) => (0, Some((v * 100.0).round() as i64)),
                        _ => { ecriture.erreur.set(Some("Montant entre 0,01 et 100 000 €.".into())); return; }
                    }
                };
                let n = nature.get_untracked();
                let rang_min = if n == "fratrie" { rang.get_untracked().trim().parse::<i16>().ok() } else { None };
                let corps = ReductionBody {
                    annee_scolaire: a,
                    code: code.get_untracked().trim().to_string(),
                    libelle: libelle.get_untracked().trim().to_string(),
                    nature: n,
                    rang_min,
                    taux_bps: bps,
                    montant_centimes: centimes,
                    categories: categories_pour_serveur(&categorie.get_untracked()),
                };
                ecriture.lancer(async move {
                    session::client().creer_reduction(&corps).await?;
                    Ok("Réduction créée.".to_string())
                });
            })
        >
            "Créer la réduction"
        </Bouton>
    }
}

/// Dates d'un droit à réduction, en clair ; rien si la réduction vaut toute l'année.
fn phrase_periode(du: Option<chrono::NaiveDate>, au: Option<chrono::NaiveDate>) -> String {
    let f = |d: chrono::NaiveDate| d.format("%d/%m/%Y").to_string();
    match (du, au) {
        (Some(d), Some(a)) => format!(" — du {} au {}", f(d), f(a)),
        (Some(d), None) => format!(" — à partir du {}", f(d)),
        (None, Some(a)) => format!(" — jusqu'au {}", f(a)),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_taux_part_en_points_de_base() {
        assert_eq!(bps_depuis_pourcentage("10"), Ok(1_000));
        assert_eq!(bps_depuis_pourcentage("7,5 %"), Ok(750));
        assert_eq!(bps_depuis_pourcentage("12.25"), Ok(1_225));
        assert_eq!(bps_depuis_pourcentage("100"), Ok(10_000));
    }

    #[test]
    fn un_taux_incoherent_est_refuse_avant_l_envoi() {
        for t in [
            "",
            "0",
            "101",
            "7,555",
            "abc",
            "-5",
            "30000000",
            "99999999999",
        ] {
            assert!(bps_depuis_pourcentage(t).is_err(), "{t}");
        }
    }

    #[test]
    fn toutes_les_categories_partent_en_toutes_lettres() {
        let v = categories_pour_serveur("toutes");
        assert_eq!(
            v,
            ["scolarite", "restauration", "internat", "activite", "frais"]
        );
        assert_eq!(libelle_categories(&v), "Toutes les catégories");
        assert_eq!(categories_pour_serveur("internat"), ["internat"]);
        assert_eq!(libelle_categories(&["internat".into()]), "Internat");
    }

    #[test]
    fn chaque_action_suit_son_propre_droit() {
        let moteur = |actions: &[&str]| {
            DroitsMoteur::new(
                actions
                    .iter()
                    .map(|a| ent_web_api::DroitEffectif {
                        action: (*a).into(),
                        portee: "etablissement".into(),
                        cibles: Vec::new(),
                    })
                    .collect(),
            )
        };
        // Gérer la facturation ne suffit pas : le serveur refuserait chacun de ces boutons.
        assert_eq!(
            DroitsReductions::lire(&moteur(&["facturation.gerer"])),
            DroitsReductions::default()
        );
        let compta = DroitsReductions::lire(&moteur(&["facturation.tarifs"]));
        assert!(compta.creer && !compta.fratrie, "la fratrie se vote");
        assert!(
            DroitsReductions::lire(&moteur(&["facturation.tarifs", "facturation.voter"])).fratrie
        );
    }

    #[test]
    fn les_dates_d_echeancier_sont_triees_et_sans_doublon() {
        let v = dates_depuis_saisie("2026-12-05\n2026-09-05; 2026-09-05, 2026-10-05").unwrap();
        assert_eq!(v.len(), 3);
        assert!(v.windows(2).all(|w| w[0] < w[1]));
        assert!(dates_depuis_saisie("").is_err());
        assert!(dates_depuis_saisie("5 septembre").is_err());
    }

    #[test]
    fn le_taux_se_relit_en_pourcentage() {
        assert_eq!(phrase_taux(1_000), "10 %");
        assert_eq!(phrase_taux(750), "7,50 %");
    }
}
