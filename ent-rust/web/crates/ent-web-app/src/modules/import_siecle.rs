//! `/web/imports/siecle` : import des exports SIECLE BEE (socle 9, lot X5, expérimental).
//!
//! L'établissement dépose ses fichiers XML ; le serveur (droit `imports.appliquer`) contrôle
//! l'UAI et l'année, lit les fichiers, puis renvoie un **rapport** et un **aperçu**. Rien n'est
//! écrit tant que la personne n'a pas validé le lot affiché ; un nouveau dépôt remplace l'aperçu.
//! Aucune règle métier ici : l'écran envoie les octets, affiche et relaie la validation.

use base64::Engine as _;
use ent_types::inscriptions::{
    ApercuSiecleDto, ImportSiecleBody, LigneImportDto, LotImportDto, RapportSiecleDto,
    TraiterLigneBody,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChargementLong, EnTetePage, EtatVide, LienBouton,
    Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_IMPORT_SIECLE: &str = "/web/imports/siecle";

/// Nombre maximal de lignes détaillées à l'écran (le serveur en garde le compte exact).
const LIGNES_AFFICHEES: usize = 100;

// ---------------------------------------------------------------------------------------
// Modèle d'écran (pur, testé en natif)
// ---------------------------------------------------------------------------------------

/// Compteurs du rapport, dans l'ordre d'affichage (libellé, valeur) ; les zéros utiles restent.
pub fn lignes_rapport(r: &RapportSiecleDto) -> Vec<(&'static str, i32)> {
    vec![
        ("Élèves lus dans le fichier", r.nb_eleves_lus),
        ("Élèves sortis (ignorés)", r.nb_sortis_ignores),
        ("Doublons dans le fichier (ignorés)", r.nb_doublons_ignores),
        ("Sans INE", r.nb_sans_ine),
        ("Sans division", r.nb_sans_division),
        ("Responsables lus", r.nb_responsables_lus),
        ("Élèves sans responsable", r.nb_sans_responsable),
        ("Liens vers un responsable absent", r.nb_liens_orphelins),
        (
            "Responsables au-delà de deux (non repris)",
            r.nb_responsables_en_trop,
        ),
        (
            "Responsables non légaux (repris sans aucun droit)",
            r.nb_non_legaux,
        ),
        (
            "dont « responsable légal » absent ou inconnu (à vérifier)",
            r.nb_legal_a_verifier,
        ),
    ]
}

/// Répartition des liens de parenté lus, à vérifier avant de valider (hypothèse du lecteur).
pub fn repartition_parente(r: &RapportSiecleDto) -> String {
    format!(
        "pères : {} · mères : {} · tuteurs : {} · autres : {}",
        r.nb_pere, r.nb_mere, r.nb_tuteur, r.nb_autre
    )
}

/// Libellé et ton d'un statut de ligne du lot.
pub fn statut_ligne(statut: &str) -> (&'static str, TonEtat) {
    match statut {
        "a_creer" => ("À créer", TonEtat::Ok),
        "existant" => ("Déjà présent", TonEtat::Neutre),
        "rejet" => ("Rejeté", TonEtat::Mal),
        _ => ("Autre", TonEtat::Neutre),
    }
}

/// Lignes à détailler : les rejets d'abord, puis les élèves déjà présents ; les créations
/// (le cas normal) ne sont que comptées. Retourne aussi le nombre de lignes non montrées.
pub fn lignes_a_detailler(lot: &LotImportDto) -> (Vec<LigneImportDto>, usize) {
    let mut v: Vec<&LigneImportDto> = lot.lignes.iter().filter(|l| l.statut == "rejet").collect();
    v.extend(
        lot.lignes
            .iter()
            .filter(|l| l.statut == "existant" && l.changement_classe.is_none()),
    );
    let total = v.len();
    let montrees: Vec<LigneImportDto> = v.into_iter().take(LIGNES_AFFICHEES).cloned().collect();
    let cachees = total - montrees.len();
    (montrees, cachees)
}

/// Un lot ne se valide que s'il reste quelque chose à faire et qu'il n'est pas déjà traité. Des
/// élèves déjà présents suffisent : la validation complète leur régime s'il manque.
pub fn peut_valider(lot: &LotImportDto) -> bool {
    lot.statut == "previsualise"
        && (lot.nb_a_creer > 0 || lot.nb_changements_classe > 0 || lot.nb_existantes > 0)
}

/// Couples de responsables légaux des élèves à créer : (nom du couple, ligne à traiter,
/// nombre d'élèves, séparés), filtrés par nom ; et le nombre de couples non montrés. Un couple dont un seul enfant
/// est séparé (courriel différent d'une ligne à l'autre, homonymes) donne deux entrées : rien ne reste caché.
pub fn couples(
    lot: &LotImportDto,
    filtre: &str,
) -> (Vec<(String, uuid::Uuid, usize, bool)>, usize) {
    let filtre = filtre.trim().to_lowercase();
    let mut m = std::collections::BTreeMap::<(String, bool), (uuid::Uuid, usize)>::new();
    for l in &lot.lignes {
        if let Some(f) = &l.foyer_parents {
            if f.parents.to_lowercase().contains(&filtre) {
                m.entry((f.parents.clone(), f.separes))
                    .or_insert((l.id, 0))
                    .1 += 1;
            }
        }
    }
    let total = m.len();
    let v: Vec<_> = m
        .into_iter()
        .take(LIGNES_AFFICHEES)
        .map(|((nom, separes), (id, n))| (nom, id, n, separes))
        .collect();
    let cachees = total - v.len();
    (v, cachees)
}

/// Mouvements « 6A → 5B » et leur nombre, sur les changements prévus ou faits.
pub fn mouvements(lot: &LotImportDto) -> Vec<(String, usize)> {
    let mut m = std::collections::BTreeMap::<String, usize>::new();
    for c in lot
        .lignes
        .iter()
        .filter_map(|l| l.changement_classe.as_ref())
    {
        if matches!(c.decision.as_str(), "appliquer" | "changee") {
            *m.entry(libelle_mouvement(c.avant.as_deref(), &c.apres))
                .or_default() += 1;
        }
    }
    m.into_iter().collect()
}

pub fn libelle_mouvement(avant: Option<&str>, apres: &str) -> String {
    format!("{} → {apres}", avant.unwrap_or("sans classe"))
}

/// Changements à montrer, ceux qui demandent un regard d'abord (classe posée à la main,
/// impossibles), filtrés par nom ; et le nombre de lignes non montrées.
pub fn changements_a_montrer(lot: &LotImportDto, filtre: &str) -> (Vec<LigneImportDto>, usize) {
    let filtre = filtre.trim().to_lowercase();
    let mut v: Vec<&LigneImportDto> = lot
        .lignes
        .iter()
        .filter(|l| l.changement_classe.is_some())
        .filter(|l| {
            format!("{} {}", l.eleve_prenom, l.eleve_nom)
                .to_lowercase()
                .contains(&filtre)
        })
        .collect();
    v.sort_by_key(|l| {
        l.changement_classe
            .as_ref()
            .map_or(1, |c| u8::from(!c.a_la_main && c.decision != "impossible"))
    });
    let total = v.len();
    let montrees: Vec<LigneImportDto> = v.into_iter().take(LIGNES_AFFICHEES).cloned().collect();
    let cachees = total - montrees.len();
    (montrees, cachees)
}

// ---------------------------------------------------------------------------------------
// Lecture du fichier choisi (navigateur)
// ---------------------------------------------------------------------------------------

/// Octets du premier fichier choisi : `Ok(None)` si aucun.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn octets_choisis(
    input: &web_sys::HtmlInputElement,
) -> Result<Option<(String, Vec<u8>)>, String> {
    let Some(f) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if f.size() > 6.0 * 1024.0 * 1024.0 {
        return Err("Ce fichier dépasse 6 Mo.".into());
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    Ok(Some((
        f.name(),
        web_sys::js_sys::Uint8Array::new(&tampon).to_vec(),
    )))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn octets_choisis(
    _input: &web_sys::HtmlInputElement,
) -> Result<Option<(String, Vec<u8>)>, String> {
    Ok(None)
}

// ---------------------------------------------------------------------------------------
// Vues
// ---------------------------------------------------------------------------------------

#[component]
pub fn PageImportSiecle() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Importer SIECLE"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Importer les exports SIECLE".to_string()
            sous_titre="Déposez vos fichiers : vous voyez ce qui sera lu, signalé et rejeté avant que quoi que ce soit soit enregistré. Pour un élève déjà présent, seule la classe peut changer, et vous le voyez d'abord.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! {
                <p><LienBouton href="/web/imports/eleves".to_string() variante=Variante::Secondaire>"Importer plutôt un tableau d'élèves"</LienBouton></p>
                <Import/>
            }.into_any(),
        }}
    }
}

#[component]
fn Import() -> impl IntoView {
    let apercu = RwSignal::new(None::<ApercuSiecleDto>);
    view! {
        <Depot apercu=apercu/>
        {move || apercu.get().map(|a| view! { <Apercu apercu=a courant=apercu/> })}
    }
}

#[component]
fn Depot(apercu: RwSignal<Option<ApercuSiecleDto>>) -> impl IntoView {
    let champ_eleves = NodeRef::<leptos::html::Input>::new();
    let champ_resp = NodeRef::<leptos::html::Input>::new();
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(ce), Some(cr)) = (champ_eleves.get_untracked(), champ_resp.get_untracked())
        else {
            return;
        };
        if ecr.en_cours.get_untracked() {
            return;
        }
        erreur.set(None);
        ecr.en_cours.set(true);
        spawn_local(async move {
            let resultat = async {
                let (nom, eleves) = octets_choisis(&ce).await?.ok_or_else(|| {
                    "Choisissez le fichier des élèves (ElevesSansAdresses.xml).".to_string()
                })?;
                let resp = octets_choisis(&cr).await?;
                let b64 = base64::engine::general_purpose::STANDARD;
                let corps = ImportSiecleBody {
                    nom_fichier: nom,
                    eleves_xml_b64: b64.encode(eleves),
                    responsables_xml_b64: resp.map(|(_, o)| b64.encode(o)),
                };
                session::client()
                    .previsualiser_import_siecle(&corps)
                    .await
                    .map_err(message_echec)
            }
            .await;
            match resultat {
                Ok(a) => {
                    apercu.set(Some(a));
                    ecr.annonce
                        .set("Fichiers lus : consultez le rapport et l'aperçu.".into());
                }
                Err(m) => {
                    apercu.set(None);
                    erreur.set(Some(m));
                }
            }
            ecr.en_cours.set(false);
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="sie-depot">
            <h2 id="sie-depot" class="vs-section-titre">"Déposer les fichiers"</h2>
            <p>"Exports XML de SIECLE BEE de l'année en cours, décompressés. Lecteur expérimental : relisez l'aperçu avant de valider."</p>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="sie-eleves">"Élèves (ElevesSansAdresses.xml)"</label>
                    <input id="sie-eleves" class="ui-champ__controle" type="file" accept=".xml,text/xml,application/xml" node_ref=champ_eleves/>
                </div>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="sie-resp">"Responsables (ResponsablesAvecAdresses.xml), facultatif"</label>
                    <input id="sie-resp" class="ui-champ__controle" type="file" accept=".xml,text/xml,application/xml" node_ref=champ_resp/>
                </div>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Lire les fichiers"</Bouton></div>
                <Show when=move || ecr.en_cours.get()>
                    <ChargementLong libelle="Lecture des fichiers SIECLE…" lignes=1/>
                </Show>
            </form>
        </section>
    }
}

#[component]
fn Apercu(apercu: ApercuSiecleDto, courant: RwSignal<Option<ApercuSiecleDto>>) -> impl IntoView {
    let ApercuSiecleDto { rapport, lot } = apercu;
    let notes = rapport.notes.clone();
    let avertissements = rapport.avertissements.clone();
    let masques = (rapport.nb_avertissements as usize).saturating_sub(avertissements.len());
    let (detail, cachees) = lignes_a_detailler(&lot);
    let valider_ok = peut_valider(&lot);
    let lot_id = lot.id;
    let lot_classes = lot.clone();
    let lot_couples = lot.clone();
    let avertissements_lot = lot.avertissements.clone();
    let nb_classes = lot.nb_changements_classe;
    let (nb_creer, nb_exist, nb_rejets, nb_creees) = (
        lot.nb_a_creer,
        lot.nb_existantes,
        lot.nb_rejets,
        lot.nb_creees,
    );
    let statut_lot = lot.statut.clone();
    let compteurs = lignes_rapport(&rapport);
    let parente = repartition_parente(&rapport);
    let uai = rapport.uai.clone().unwrap_or_else(|| "non indiquée".into());
    let uai_confirmee = rapport.uai_confirmee;
    let annee = rapport
        .annee
        .map(|a| format!("{a}-{}", a + 1))
        .unwrap_or_else(|| "non indiquée".into());
    let confirme = RwSignal::new(false);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let maj = Callback::new(move |l: LotImportDto| {
        courant.update(|c| {
            if let Some(a) = c {
                a.lot = l;
            }
        });
    });
    let valider = move |_| {
        ecr.lancer(async move {
            let l = session::client().appliquer_import(lot_id).await?;
            courant.update(|c| {
                if let Some(a) = c {
                    a.lot = l.clone();
                }
            });
            Ok(format!(
                "{} élève(s) créé(s), {} changement(s) de classe.",
                l.nb_creees, l.nb_changements_classe
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="sie-rapport">
            <h2 id="sie-rapport" class="vs-section-titre">"Rapport de lecture"</h2>
            <p>
                "UAI du fichier : "<strong>{uai}</strong>" · année : "<strong>{annee}</strong>" · "
                {if uai_confirmee { "UAI conforme à votre établissement." } else { "UAI non vérifiable (voir les notes)." }}
            </p>
            <ul class="pile">
                {compteurs.into_iter().map(|(l, n)| view! { <li>{l}" : "<strong>{n}</strong></li> }).collect_view()}
            </ul>
            <p>"Liens de parenté lus : "{parente}" (vérifiez cette répartition)."</p>
            {notes.into_iter().map(|n| view! { <Alerte niveau=Niveau::Info titre=n/> }).collect_view()}
            {(!avertissements.is_empty()).then(|| view! {
                <h3>"À vérifier"</h3>
                <ul class="pile">
                    {avertissements.into_iter().map(|a| view! { <li>{a.message}{a.eleve_id.map(|i| format!(" (ELEVE_ID {i})"))}</li> }).collect_view()}
                </ul>
            })}
            {(masques > 0).then(|| view! { <p>{format!("{masques} autre(s) avertissement(s) non détaillé(s).")}</p> })}
        </section>
        <section class="fgc-section" aria-labelledby="sie-apercu">
            <h2 id="sie-apercu" class="vs-section-titre">"Aperçu : ce qui sera enregistré"</h2>
            <p>
                <strong>{nb_creer}</strong>" à créer · "<strong>{nb_exist}</strong>" déjà présents, dont "<strong>{nb_classes}</strong>" changent de classe · "
                <strong>{nb_rejets}</strong>" rejetés"
            </p>
            {(detail.is_empty()).then(|| view! { <EtatVide titre="Rien à signaler" message="Aucun rejet ni élève déjà présent dans ce fichier."/> })}
            {detail.into_iter().map(|l| {
                let (lib, ton) = statut_ligne(&l.statut);
                view! {
                    <article class="pile carte">
                        <h3>{format!("Ligne {} · {} {}", l.numero, l.eleve_prenom, l.eleve_nom)}" "<Badge libelle=lib.to_string() ton=ton/></h3>
                        {(!l.motifs.is_empty()).then(|| view! { <p>{l.motifs.join(" ; ")}</p> })}
                    </article>
                }
            }).collect_view()}
            {(cachees > 0).then(|| view! { <p>{format!("{cachees} autre(s) ligne(s) non affichée(s).")}</p> })}
            {avertissements_lot.into_iter().map(|a| view! { <Alerte niveau=Niveau::Info titre=a/> }).collect_view()}
            <ChangementsClasse lot=lot_classes maj=maj/>
            <FoyersDesParents lot=lot_couples maj=maj/>
            {if valider_ok {
                view! {
                    <div class="fgc-formulaire">
                        <Case id="sie-confirme" libelle=format!("J'ai relu l'aperçu : créer {nb_creer} élève(s) et changer {nb_classes} classe(s) maintenant ; un régime manquant est aussi complété") coche=confirme/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(valider)>"Valider l'import"</Bouton>
                        </div>
                    </div>
                }.into_any()
            } else if statut_lot == "applique" {
                view! { <Alerte niveau=Niveau::Succes titre=format!("Import appliqué : {nb_creees} élève(s) créé(s), {nb_classes} changement(s) de classe.")/> }.into_any()
            } else {
                view! { <Alerte niveau=Niveau::Info titre="Rien à créer ni à changer dans ce lot."/> }.into_any()
            }}
        </section>
    }
}

#[component]
pub(crate) fn ChangementsClasse(lot: LotImportDto, maj: Callback<LotImportDto>) -> impl IntoView {
    if lot.lignes.iter().all(|l| l.changement_classe.is_none()) {
        return ().into_any();
    }
    let lot_id = lot.id;
    let modifiable = lot.statut == "previsualise";
    let resume = mouvements(&lot);
    let filtre = RwSignal::new(String::new());
    let lignes = StoredValue::new(lot);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    // Enregistre le choix d'une ligne puis relit le lot (compteurs exacts).
    let choisir = move |ligne: uuid::Uuid, action: &'static str, classe: Option<String>| {
        ecr.lancer(async move {
            let b = TraiterLigneBody {
                action: action.to_string(),
                corrections: classe
                    .into_iter()
                    .map(|c| ("classe".to_string(), c))
                    .collect(),
            };
            session::client().traiter_ligne_import(ligne, &b).await?;
            maj.run(session::client().lot_import(lot_id).await?);
            Ok("Choix enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <h3>"Changements de classe"</h3>
        <p>"Les affectations passées ne sont pas modifiées. Une classe posée à la main est gardée tant que vous ne demandez pas son remplacement."</p>
        <ul class="pile">
            {resume.into_iter().map(|(m, n)| view! { <li>{m}" : "<strong>{n}</strong></li> }).collect_view()}
        </ul>
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="sie-filtre">"Chercher un élève"</label>
            <input id="sie-filtre" class="ui-champ__controle" type="search" on:input=move |ev| filtre.set(event_target_value(&ev))/>
        </div>
        {move || {
            let (a_montrer, cachees) = lignes.with_value(|l| changements_a_montrer(l, &filtre.get()));
            view! {
                {a_montrer.into_iter().filter_map(|l| {
                    let c = l.changement_classe?;
                    let id = l.id;
                    let (lib, ton) = match c.decision.as_str() {
                        "appliquer" => ("Changera de classe", TonEtat::Ok),
                        "garder" => ("Classe actuelle gardée", TonEtat::Neutre),
                        "changee" => ("Classe changée", TonEtat::Ok),
                        _ => ("Non modifiée", TonEtat::Mal),
                    };
                    let a_choisir = modifiable && matches!(c.decision.as_str(), "appliquer" | "garder");
                    let autre = RwSignal::new(String::new());
                    let champ = format!("sie-classe-{id}");
                    let mouvement = libelle_mouvement(c.avant.as_deref(), &c.apres);
                    let garde = c.decision == "garder";
                    let apres = c.apres.clone();
                    Some(view! {
                        <article class="pile carte">
                            <h4>{format!("{} {} : {mouvement}", l.eleve_prenom, l.eleve_nom)}" "<Badge libelle=lib.to_string() ton=ton/></h4>
                            {c.a_la_main.then(|| view! { <p>"La classe actuelle a été posée à la main."</p> })}
                            {(!l.motifs.is_empty()).then(|| view! { <p>{l.motifs.join(" ; ")}</p> })}
                            {a_choisir.then(|| view! {
                                <div class="fgc-actions">
                                    <Bouton en_cours=ecr.en_cours on_click=Callback::new(move |()| choisir(id, if garde { "classe_appliquer" } else { "classe_garder" }, None))>
                                        {if garde { format!("Passer en {apres}") } else { "Garder la classe actuelle".to_string() }}
                                    </Bouton>
                                    <label class="ui-champ__libelle" for=champ.clone()>"Autre classe"</label>
                                    <input id=champ class="ui-champ__controle" on:input=move |ev| autre.set(event_target_value(&ev))/>
                                    <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || autre.get().trim().is_empty())
                                        on_click=Callback::new(move |()| choisir(id, "classe_appliquer", Some(autre.get_untracked())))>
                                        "Choisir cette classe"
                                    </Bouton>
                                </div>
                            })}
                        </article>
                    })
                }).collect_view()}
                {(cachees > 0).then(|| view! { <p>{format!("{cachees} autre(s) changement(s) : cherchez un nom pour les voir.")}</p> })}
            }
        }}
    }
    .into_any()
}

#[component]
pub(crate) fn FoyersDesParents(lot: LotImportDto, maj: Callback<LotImportDto>) -> impl IntoView {
    if lot.lignes.iter().all(|l| l.foyer_parents.is_none()) {
        return ().into_any();
    }
    let lot_id = lot.id;
    let modifiable = lot.statut == "previsualise";
    let filtre = RwSignal::new(String::new());
    let lot = StoredValue::new(lot);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let choisir = move |ligne: uuid::Uuid, action: &'static str| {
        ecr.lancer(async move {
            let b = TraiterLigneBody {
                action: action.to_string(),
                corrections: Default::default(),
            };
            session::client().traiter_ligne_import(ligne, &b).await?;
            maj.run(session::client().lot_import(lot_id).await?);
            Ok("Choix enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <h3>"Foyers des parents"</h3>
        <p>"Le fichier ne dit pas si les parents vivent ensemble. Sans choix de votre part, les deux responsables légaux sont dans le même foyer."</p>
        <div class="ui-champ">
            <label class="ui-champ__libelle" for="sie-filtre-parents">"Chercher un parent"</label>
            <input id="sie-filtre-parents" class="ui-champ__controle" type="search" on:input=move |ev| filtre.set(event_target_value(&ev))/>
        </div>
        {move || {
            let (liste, cachees) = lot.with_value(|l| couples(l, &filtre.get()));
            view! {
                {liste.into_iter().map(|(parents, ligne, n, separes)| view! {
                    <article class="pile carte">
                        <h4>{parents}" "<Badge libelle=if separes { "Deux foyers" } else { "Même foyer" }.to_string() ton=TonEtat::Neutre/></h4>
                        <p>{format!("{n} élève(s)")}</p>
                        {modifiable.then(|| view! {
                            <div class="fgc-actions">
                                <Bouton en_cours=ecr.en_cours on_click=Callback::new(move |()| choisir(ligne, if separes { "parents_reunir" } else { "parents_separer" }))>
                                    {if separes { "Remettre dans le même foyer" } else { "Ils sont séparés : deux foyers" }}
                                </Bouton>
                            </div>
                        })}
                    </article>
                }).collect_view()}
                {(cachees > 0).then(|| view! { <p>{format!("{cachees} autre(s) couple(s) : cherchez un nom pour les voir.")}</p> })}
            }
        }}
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::inscriptions::ChangementClasseImportDto;
    use uuid::Uuid;

    fn ligne(n: i32, statut: &str) -> LigneImportDto {
        LigneImportDto {
            id: Uuid::nil(),
            numero: n,
            statut: statut.into(),
            motifs: vec![],
            eleve_nom: "A".into(),
            eleve_prenom: "B".into(),
            eleve_id: None,
            changement_classe: None,
            foyer_parents: None,
        }
    }

    fn lot(lignes: Vec<LigneImportDto>, statut: &str, a_creer: i32) -> LotImportDto {
        LotImportDto {
            responsables_legaux: "fichier".into(),
            avertissements: Vec::new(),
            id: Uuid::nil(),
            format: "scolia_eleves_v1".into(),
            nom_fichier: "f".into(),
            statut: statut.into(),
            nb_lignes: lignes.len() as i32,
            nb_a_creer: a_creer,
            nb_existantes: 0,
            nb_rejets: 0,
            nb_creees: 0,
            nb_changements_classe: 0,
            lignes,
        }
    }

    #[test]
    fn rejets_d_abord_creations_comptees_seulement() {
        let l = lot(
            vec![ligne(1, "a_creer"), ligne(2, "existant"), ligne(3, "rejet")],
            "previsualise",
            1,
        );
        let (v, cachees) = lignes_a_detailler(&l);
        assert_eq!(v.iter().map(|x| x.numero).collect::<Vec<_>>(), vec![3, 2]);
        assert_eq!(cachees, 0);
    }

    #[test]
    fn affichage_borne() {
        let l = lot(
            (0..250).map(|i| ligne(i, "rejet")).collect(),
            "previsualise",
            0,
        );
        let (v, cachees) = lignes_a_detailler(&l);
        assert_eq!(v.len(), LIGNES_AFFICHEES);
        assert_eq!(cachees, 150);
    }

    #[test]
    fn validation_seulement_si_a_creer_et_previsualise() {
        assert!(peut_valider(&lot(vec![], "previsualise", 2)));
        assert!(!peut_valider(&lot(vec![], "previsualise", 0)));
        assert!(!peut_valider(&lot(vec![], "applique", 2)));
        let mut connus = lot(vec![], "previsualise", 0);
        connus.nb_existantes = 3;
        assert!(peut_valider(&connus));
    }

    fn change(n: i32, a_la_main: bool, decision: &str) -> LigneImportDto {
        LigneImportDto {
            changement_classe: Some(ChangementClasseImportDto {
                avant: Some("6A".into()),
                apres: "5B".into(),
                a_la_main,
                decision: decision.into(),
            }),
            ..ligne(n, "existant")
        }
    }

    #[test]
    fn changements_resumes_et_les_cas_a_regarder_d_abord() {
        let mut l = lot(
            vec![change(1, false, "appliquer"), change(2, true, "garder")],
            "previsualise",
            0,
        );
        assert_eq!(mouvements(&l), vec![("6A → 5B".to_string(), 1)]);
        let (v, _) = changements_a_montrer(&l, "");
        assert_eq!(v.iter().map(|x| x.numero).collect::<Vec<_>>(), vec![2, 1]);
        assert!(changements_a_montrer(&l, "zzz").0.is_empty());
        assert!(lignes_a_detailler(&l).0.is_empty());
        assert!(!peut_valider(&l));
        l.nb_changements_classe = 1;
        assert!(peut_valider(&l));
    }

    #[test]
    fn libelles() {
        assert_eq!(statut_ligne("rejet").0, "Rejeté");
        assert_eq!(statut_ligne("inconnu").0, "Autre");
    }
}
