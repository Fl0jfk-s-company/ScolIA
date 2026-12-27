//! `/web/imports/sts` : import de la structure d'un export STS-web (socle 9, lot X6, expérimental).
//!
//! L'établissement dépose `sts_emp_<UAI>_<année>.xml` ; le serveur (droit `imports.appliquer`)
//! contrôle l'UAI et l'année, lit les divisions, groupes, matières et services, puis renvoie un
//! **rapport** et un **aperçu** de ce qui serait créé. Rien n'est écrit avant la validation, qui
//! relit le fichier et ne crée que ce qui manque : on peut donc rejouer l'import après avoir
//! rattaché un enseignant. Aucune règle métier ici : l'écran envoie les octets et affiche.

use base64::Engine as _;
use ent_types::imports_sts::{
    ApercuStsDto, BilanStsDto, ImportStsBody, LigneServiceStsDto, LigneStructureStsDto,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChargementLong, EnTetePage, EtatVide, Niveau,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::modules::import_siecle::octets_choisis;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_IMPORT_STS: &str = "/web/imports/sts";

/// Nombre maximal de lignes de service détaillées à l'écran (le bilan garde les comptes exacts).
const LIGNES_AFFICHEES: usize = 150;

// ---------------------------------------------------------------------------------------
// Modèle d'écran (pur, testé en natif)
// ---------------------------------------------------------------------------------------

/// Compteurs du bilan, dans l'ordre d'affichage (libellé, valeur). `applique` : « créés »
/// plutôt que « à créer ».
pub fn lignes_bilan(b: &BilanStsDto, applique: bool) -> Vec<(String, i32)> {
    let verbe = if applique { "créé(e)s" } else { "à créer" };
    vec![
        (format!("Divisions {verbe}"), b.divisions_nouvelles),
        ("Divisions déjà présentes".into(), b.divisions_existantes),
        (format!("Groupes {verbe}"), b.groupes_nouveaux),
        ("Groupes déjà présents".into(), b.groupes_existants),
        (format!("Matières {verbe}"), b.matieres_nouvelles),
        ("Matières déjà présentes".into(), b.matieres_existantes),
        (format!("Services {verbe}"), b.services_nouveaux),
        ("Services déjà présents".into(), b.services_existants),
        (
            "Services en attente d'un enseignant rattaché".into(),
            b.services_non_rattaches,
        ),
        ("Services impossibles".into(), b.services_impossibles),
    ]
}

/// Libellé et ton d'un statut de ligne (structure ou service).
pub fn statut_ligne(statut: &str) -> (&'static str, TonEtat) {
    match statut {
        "a_creer" => ("À créer", TonEtat::Ok),
        "cree" => ("Créé", TonEtat::Ok),
        "existant" => ("Déjà présent (inchangé)", TonEtat::Neutre),
        "archivee" => ("Archivée (non réutilisée)", TonEtat::Avertissement),
        "enseignant_non_rattache" => ("Enseignant à rattacher", TonEtat::Avertissement),
        "enseignant_inactif" => ("Compte sans rôle de personnel", TonEtat::Avertissement),
        "cible_impossible" => ("Impossible", TonEtat::Mal),
        _ => ("Autre", TonEtat::Neutre),
    }
}

/// Rang d'affichage d'un statut de service : ce qui demande une action d'abord.
fn rang(statut: &str) -> u8 {
    match statut {
        "cible_impossible" => 0,
        "enseignant_non_rattache" | "enseignant_inactif" => 1,
        "a_creer" | "cree" => 2,
        _ => 3,
    }
}

/// Services à détailler : les cas à traiter d'abord, les services déjà présents ne sont que
/// comptés. Retourne aussi le nombre de lignes non montrées.
pub fn services_a_detailler(services: &[LigneServiceStsDto]) -> (Vec<LigneServiceStsDto>, usize) {
    let mut v: Vec<&LigneServiceStsDto> =
        services.iter().filter(|s| s.statut != "existant").collect();
    v.sort_by_key(|s| rang(&s.statut));
    let total = v.len();
    let montres: Vec<LigneServiceStsDto> = v.into_iter().take(LIGNES_AFFICHEES).cloned().collect();
    let caches = total - montres.len();
    (montres, caches)
}

/// Éléments de structure à créer (les existants ne sont que comptés).
pub fn structure_a_creer(structure: &[LigneStructureStsDto]) -> Vec<&LigneStructureStsDto> {
    structure
        .iter()
        .filter(|l| matches!(l.statut.as_str(), "a_creer" | "cree" | "archivee"))
        .collect()
}

/// Libellé du genre d'une ligne de structure.
pub fn genre(g: &str) -> &'static str {
    match g {
        "division" => "Division",
        "groupe" => "Groupe",
        "matiere" => "Matière",
        _ => "Élément",
    }
}

/// Heures hebdomadaires lisibles (`350` → « 3 h 30 »).
pub fn heures(centiemes: Option<i32>) -> String {
    match centiemes {
        None => "—".into(),
        Some(c) => {
            let minutes = (c * 60 + 50) / 100;
            let (h, m) = (minutes / 60, minutes % 60);
            if m == 0 {
                format!("{h} h")
            } else {
                format!("{h} h {m:02}")
            }
        }
    }
}

/// Valider n'a de sens que sur un aperçu, quand il y a quelque chose à créer.
pub fn peut_valider(a: &ApercuStsDto) -> bool {
    let b = &a.bilan;
    !a.applique
        && b.divisions_nouvelles + b.groupes_nouveaux + b.matieres_nouvelles + b.services_nouveaux
            > 0
}

// ---------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------

#[component]
pub fn PageImportSts() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Importer STS-web"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Importer la structure depuis STS-web".to_string()
            sous_titre="Déposez l'export des emplois du temps : vous voyez les divisions, groupes, matières et services qui seront créés avant que quoi que ce soit soit enregistré. Rien d'existant n'est modifié ; vous pouvez rejouer l'import.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Import/> }.into_any(),
        }}
    }
}

#[component]
fn Import() -> impl IntoView {
    let apercu = RwSignal::new(None::<ApercuStsDto>);
    // Le corps de la dernière lecture : la validation relit le même fichier côté serveur.
    let corps = RwSignal::new(None::<ImportStsBody>);
    view! {
        <Depot apercu=apercu corps=corps/>
        {move || apercu.get().map(|a| view! { <Apercu apercu=a courant=apercu corps=corps/> })}
    }
}

#[component]
fn Depot(
    apercu: RwSignal<Option<ApercuStsDto>>,
    corps: RwSignal<Option<ImportStsBody>>,
) -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let autre_annee = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = champ.get_untracked() else {
            return;
        };
        if ecr.en_cours.get_untracked() {
            return;
        }
        erreur.set(None);
        ecr.en_cours.set(true);
        let autre = autre_annee.get_untracked();
        spawn_local(async move {
            let resultat = async {
                let (nom, octets) = octets_choisis(&c)
                    .await?
                    .ok_or_else(|| "Choisissez l'export STS-web (sts_emp_….xml).".to_string())?;
                let b = ImportStsBody {
                    nom_fichier: nom,
                    sts_xml_b64: base64::engine::general_purpose::STANDARD.encode(octets),
                    annee_differente_autorisee: autre,
                };
                let a = session::client()
                    .apercu_import_sts_structure(&b)
                    .await
                    .map_err(message_echec)?;
                Ok::<_, String>((b, a))
            }
            .await;
            match resultat {
                Ok((b, a)) => {
                    corps.set(Some(b));
                    apercu.set(Some(a));
                    ecr.annonce
                        .set("Fichier lu : consultez le rapport et l'aperçu.".into());
                }
                Err(m) => {
                    corps.set(None);
                    apercu.set(None);
                    erreur.set(Some(m));
                }
            }
            ecr.en_cours.set(false);
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="sts-depot">
            <h2 id="sts-depot" class="vs-section-titre">"Déposer le fichier"</h2>
            <p>"Export XML de STS-web (menu Exports, emplois du temps), décompressé. Lecteur expérimental : relisez l'aperçu avant de valider. Le NUMEN et les dates de naissance ne sont jamais lus."</p>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="sts-fichier">"Export STS-web (sts_emp_….xml)"</label>
                    <input id="sts-fichier" class="ui-champ__controle" type="file" accept=".xml,text/xml,application/xml" node_ref=champ/>
                </div>
                <Case id="sts-annee" libelle="Je prépare une autre année scolaire que l'année courante" coche=autre_annee/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Lire le fichier"</Bouton></div>
                <Show when=move || ecr.en_cours.get()>
                    <ChargementLong libelle="Lecture du fichier STS…" lignes=1/>
                </Show>
            </form>
        </section>
    }
}

#[component]
fn Apercu(
    apercu: ApercuStsDto,
    courant: RwSignal<Option<ApercuStsDto>>,
    corps: RwSignal<Option<ImportStsBody>>,
) -> impl IntoView {
    let valider_ok = peut_valider(&apercu);
    let applique = apercu.applique;
    let ApercuStsDto {
        rapport,
        bilan,
        structure,
        services,
        ..
    } = apercu;
    let notes = rapport.notes.clone();
    let avertissements = rapport.avertissements.clone();
    let masques = (rapport.nb_avertissements as usize).saturating_sub(avertissements.len());
    let (detail, caches) = services_a_detailler(&services);
    let structure_nouvelle: Vec<LigneStructureStsDto> =
        structure_a_creer(&structure).into_iter().cloned().collect();
    let compteurs = lignes_bilan(&bilan, applique);
    let en_attente = bilan.services_non_rattaches;
    let nb_nouveaux = bilan.divisions_nouvelles
        + bilan.groupes_nouveaux
        + bilan.matieres_nouvelles
        + bilan.services_nouveaux;
    let uai = rapport.uai.clone().unwrap_or_else(|| "non indiquée".into());
    let uai_confirmee = rapport.uai_confirmee;
    let annee = rapport
        .annee
        .map(|a| format!("{a}-{}", a + 1))
        .unwrap_or_else(|| "non indiquée".into());
    let resume = format!(
        "{} division(s), {} groupe(s), {} matière(s), {} service(s), {} enseignant(s) cité(s)",
        rapport.nb_divisions,
        rapport.nb_groupes,
        rapport.nb_matieres,
        rapport.nb_services,
        rapport.nb_enseignants
    );
    let confirme = RwSignal::new(false);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let valider = move |_| {
        let Some(b) = corps.get_untracked() else {
            return;
        };
        ecr.lancer(async move {
            let a = session::client().valider_import_sts_structure(&b).await?;
            let msg = format!(
                "Import appliqué : {} service(s) créé(s).",
                a.bilan.services_nouveaux
            );
            courant.set(Some(a));
            Ok(msg)
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="sts-rapport">
            <h2 id="sts-rapport" class="vs-section-titre">"Rapport de lecture"</h2>
            <p>
                "UAI du fichier : "<strong>{uai}</strong>" · année : "<strong>{annee}</strong>" · "
                {if uai_confirmee { "UAI conforme à votre établissement." } else { "UAI non vérifiable (voir les notes)." }}
            </p>
            <p>{resume}"."</p>
            {notes.into_iter().map(|n| view! { <Alerte niveau=Niveau::Info titre=n/> }).collect_view()}
            {(!avertissements.is_empty()).then(|| view! {
                <h3>"À vérifier"</h3>
                <ul class="pile">
                    {avertissements.into_iter().map(|a| view! { <li>{a.message}</li> }).collect_view()}
                </ul>
            })}
            {(masques > 0).then(|| view! { <p>{format!("{masques} autre(s) avertissement(s) non détaillé(s).")}</p> })}
        </section>
        <section class="fgc-section" aria-labelledby="sts-apercu">
            <h2 id="sts-apercu" class="vs-section-titre">{if applique { "Résultat de l'import" } else { "Aperçu : ce qui sera enregistré" }}</h2>
            <ul class="pile">
                {compteurs.into_iter().map(|(l, n)| view! { <li>{l}" : "<strong>{n}</strong></li> }).collect_view()}
            </ul>
            {(!structure_nouvelle.is_empty()).then(|| view! {
                <h3>{if applique { "Structure créée" } else { "Structure à créer" }}</h3>
                <ul class="pile">
                    {structure_nouvelle.into_iter().map(|l| {
                        let (lib, ton) = statut_ligne(&l.statut);
                        view! {
                            <li>
                                {genre(&l.genre)}" "<strong>{l.code}</strong>" — "{l.libelle}" "
                                <Badge libelle=lib.to_string() ton=ton/>
                                {l.detail.map(|d| format!(" ({d})"))}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {(en_attente > 0).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("{en_attente} service(s) attendent un enseignant rattaché : ajoutez son identifiant STS dans la fiche de l'agent, puis rejouez l'import (rien n'est dupliqué).")/>
            })}
            {detail.is_empty().then(|| view! { <EtatVide titre="Aucun service à détailler" message="Tous les services du fichier sont déjà présents, ou le fichier n'en contient pas."/> })}
            {detail.into_iter().map(|s| {
                let (lib, ton) = statut_ligne(&s.statut);
                let enseignant = s.enseignant_nom.clone().unwrap_or_else(|| "Enseignant sans nom".into());
                view! {
                    <article class="pile carte">
                        <h3>
                            {format!("{} · {} ({})", s.matiere_libelle, s.cible_code, if s.cible_nature == "groupe" { "groupe" } else { "division" })}" "
                            <Badge libelle=lib.to_string() ton=ton/>
                        </h3>
                        <p>{format!("{enseignant} (identifiant STS {}) · {}", s.enseignant_id_sts, heures(s.heures_centiemes))}</p>
                        {s.detail.map(|d| view! { <p>{d}</p> })}
                    </article>
                }
            }).collect_view()}
            {(caches > 0).then(|| view! { <p>{format!("{caches} autre(s) ligne(s) non affichée(s).")}</p> })}
            {if valider_ok {
                view! {
                    <div class="fgc-formulaire">
                        <Case id="sts-confirme" libelle=format!("J'ai relu le rapport : créer ces {nb_nouveaux} élément(s) maintenant") coche=confirme/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(valider)>"Valider l'import"</Bouton>
                        </div>
                    </div>
                }.into_any()
            } else if applique {
                view! { <Alerte niveau=Niveau::Succes titre="Import appliqué. Rejouer le même fichier ne crée rien de plus."/> }.into_any()
            } else {
                view! { <Alerte niveau=Niveau::Info titre="Rien à créer : la structure du fichier est déjà en place."/> }.into_any()
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(statut: &str, nom: &str) -> LigneServiceStsDto {
        LigneServiceStsDto {
            enseignant_id_sts: "1".into(),
            enseignant_nom: Some("N P".into()),
            matiere_code: "M".into(),
            matiere_libelle: "Maths".into(),
            cible_nature: "division".into(),
            cible_code: nom.into(),
            heures_centiemes: Some(350),
            statut: statut.into(),
            detail: None,
        }
    }

    fn apercu(applique: bool, nouveaux: i32) -> ApercuStsDto {
        ApercuStsDto {
            applique,
            rapport: ent_types::imports_sts::RapportStsDto {
                uai: None,
                uai_confirmee: false,
                annee: None,
                nb_divisions: 0,
                nb_groupes: 0,
                nb_matieres: 0,
                nb_services: 0,
                nb_enseignants: 0,
                nb_doublons_ignores: 0,
                nb_services_sans_enseignant: 0,
                nb_services_sans_cible: 0,
                nb_services_sans_matiere: 0,
                nb_matieres_inconnues: 0,
                nb_cibles_inconnues: 0,
                nb_avertissements: 0,
                avertissements: vec![],
                notes: vec![],
            },
            bilan: BilanStsDto {
                services_nouveaux: nouveaux,
                ..Default::default()
            },
            structure: vec![],
            services: vec![],
        }
    }

    #[test]
    fn cas_a_traiter_d_abord_existants_comptes_seulement() {
        let l = vec![
            service("existant", "6A"),
            service("a_creer", "6B"),
            service("enseignant_non_rattache", "6C"),
            service("cible_impossible", "6D"),
        ];
        let (v, caches) = services_a_detailler(&l);
        let codes: Vec<&str> = v.iter().map(|s| s.cible_code.as_str()).collect();
        assert_eq!(codes, vec!["6D", "6C", "6B"]);
        assert_eq!(caches, 0);
    }

    #[test]
    fn affichage_borne() {
        let l: Vec<_> = (0..300)
            .map(|i| service("a_creer", &format!("C{i}")))
            .collect();
        let (v, caches) = services_a_detailler(&l);
        assert_eq!(v.len(), LIGNES_AFFICHEES);
        assert_eq!(caches, 150);
    }

    #[test]
    fn validation_seulement_sur_un_apercu_avec_du_nouveau() {
        assert!(peut_valider(&apercu(false, 2)));
        assert!(!peut_valider(&apercu(false, 0)));
        assert!(!peut_valider(&apercu(true, 2)));
    }

    #[test]
    fn heures_lisibles() {
        assert_eq!(heures(Some(350)), "3 h 30");
        assert_eq!(heures(Some(400)), "4 h");
        assert_eq!(heures(Some(150)), "1 h 30");
        assert_eq!(heures(None), "—");
    }

    #[test]
    fn libelles_et_bilan() {
        assert_eq!(
            statut_ligne("enseignant_non_rattache").0,
            "Enseignant à rattacher"
        );
        assert_eq!(statut_ligne("zzz").0, "Autre");
        let b = lignes_bilan(&BilanStsDto::default(), true);
        assert!(b[0].0.contains("créé"));
        assert!(lignes_bilan(&BilanStsDto::default(), false)[0]
            .0
            .contains("à créer"));
    }
}
