//! `/web/imports/sts` : import de l'export STS-web (socle 9, lot X6, expérimental).
//!
//! Le serveur (droit `personnels.gerer`) contrôle l'UAI et l'année, lit le fichier et indique,
//! pour chaque individu, s'il serait **créé** ou **laissé à trancher** (une personne de même
//! identité existe, ou un homonyme figure dans le fichier). Rien n'est écrit avant la validation ;
//! elle relit le fichier et réévalue chaque individu. Aucune règle métier ici.

use base64::Engine as _;
use ent_types::personnels::{ApercuStsDto, ImportStsBody, LigneStsDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, EnTetePage, EtatVide, Niveau, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_IMPORT_STS_AGENTS: &str = "/web/imports/sts-agents";
const LIGNES_AFFICHEES: usize = 100;

// -- Modèle d'écran (pur, testé en natif) -----------------------------------------------

/// Lignes à détailler : celles à trancher d'abord (elles demandent une décision) ; les
/// créations sont seulement comptées. Retourne aussi le nombre de lignes non montrées.
pub fn lignes_a_detailler(a: &ApercuStsDto) -> (Vec<LigneStsDto>, usize) {
    let v: Vec<&LigneStsDto> = a
        .lignes
        .iter()
        .filter(|l| l.statut == "a_trancher")
        .collect();
    let total = v.len();
    let montrees: Vec<LigneStsDto> = v.into_iter().take(LIGNES_AFFICHEES).cloned().collect();
    let cachees = total - montrees.len();
    (montrees, cachees)
}

/// Raison lisible pour laquelle une ligne est laissée de côté.
pub fn raison(l: &LigneStsDto) -> String {
    let mut r = Vec::new();
    if l.homonyme_dans_le_fichier {
        r.push("homonyme dans le fichier".to_string());
    }
    if !l.correspondances.is_empty() {
        let agents = l.correspondances.iter().filter(|c| c.est_agent).count();
        r.push(if agents > 0 {
            format!("{agents} agent(s) de même identité déjà présent(s)")
        } else {
            format!(
                "{} personne(s) de même identité déjà connue(s)",
                l.correspondances.len()
            )
        });
    }
    if r.is_empty() {
        r.push("agent déjà rattaché à cet identifiant STS".to_string());
    }
    r.join(" ; ")
}

pub fn peut_valider(a: &ApercuStsDto) -> bool {
    a.nb_nouveaux > 0
}

// -- Lecture du fichier (navigateur) --------------------------------------------------------

#[cfg(target_arch = "wasm32")]
async fn octets_choisis(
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
async fn octets_choisis(
    _input: &web_sys::HtmlInputElement,
) -> Result<Option<(String, Vec<u8>)>, String> {
    Ok(None)
}

// -- Vues ----------------------------------------------------------------------------------

#[component]
pub fn PageImportStsAgents() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Importer les agents (STS-web)"/>
        <EnTetePage
            surtitre="Démarrage de l'établissement".to_string()
            titre="Importer les personnels depuis STS-web".to_string()
            sous_titre="Déposez l'export emploi du temps de STS-web : vous voyez qui serait créé et qui reste à trancher avant que quoi que ce soit soit enregistré. Personne n'est fusionné automatiquement.".to_string()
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
    let courant = RwSignal::new(None::<(ImportStsBody, ApercuStsDto)>);
    view! {
        <Depot courant=courant/>
        {move || courant.get().map(|(b, a)| view! { <Apercu corps=b apercu=a courant=courant/> })}
    }
}

#[component]
fn Depot(courant: RwSignal<Option<(ImportStsBody, ApercuStsDto)>>) -> impl IntoView {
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
                    .ok_or_else(|| "Choisissez l'export de STS-web (sts_emp_….xml).".to_string())?;
                let corps = ImportStsBody {
                    nom_fichier: nom,
                    xml_b64: base64::engine::general_purpose::STANDARD.encode(octets),
                    annee_differente_autorisee: autre,
                };
                let a = session::client()
                    .sts_apercu(&corps)
                    .await
                    .map_err(message_echec)?;
                Ok::<_, String>((corps, a))
            }
            .await;
            match resultat {
                Ok(x) => {
                    courant.set(Some(x));
                    ecr.annonce
                        .set("Fichier lu : consultez le rapport et l'aperçu.".into());
                }
                Err(m) => {
                    courant.set(None);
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
            <p>"Export XML emploi du temps de STS-web. Lecteur expérimental : relisez l'aperçu avant de valider."</p>
            <form class="fgc-formulaire" on:submit=envoyer novalidate=true>
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="sts-fichier">"Export STS-web (sts_emp_….xml)"</label>
                    <input id="sts-fichier" class="ui-champ__controle" type="file" accept=".xml,text/xml,application/xml" node_ref=champ/>
                </div>
                <Case id="sts-annee" libelle="Je prépare une autre année scolaire que l'année courante" coche=autre_annee/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Lire le fichier"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Apercu(
    corps: ImportStsBody,
    apercu: ApercuStsDto,
    courant: RwSignal<Option<(ImportStsBody, ApercuStsDto)>>,
) -> impl IntoView {
    let r = apercu.rapport.clone();
    let (detail, cachees) = lignes_a_detailler(&apercu);
    let valider_ok = peut_valider(&apercu);
    let (nb_nouveaux, nb_a_trancher) = (apercu.nb_nouveaux, apercu.nb_a_trancher);
    let masques = (r.nb_avertissements as usize).saturating_sub(r.avertissements.len());
    let uai = r.uai.clone().unwrap_or_else(|| "non indiquée".into());
    let annee = r
        .annee
        .map(|a| format!("{a}-{}", a + 1))
        .unwrap_or_else(|| "non indiquée".into());
    let confirme = RwSignal::new(false);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let resultat = RwSignal::new(None::<String>);
    let valider = move |_| {
        let corps = corps.clone();
        ecr.lancer(async move {
            let res = session::client().sts_appliquer(&corps).await?;
            let m = format!(
                "{} agent(s) créé(s), {} à trancher, {} échec(s).",
                res.nb_crees, res.nb_a_trancher, res.nb_echecs
            );
            resultat.set(Some(m.clone()));
            courant.set(None);
            Ok(m)
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || resultat.get().map(|m| view! { <Alerte niveau=Niveau::Succes titre=m/> })}
        <section class="fgc-section" aria-labelledby="sts-rapport">
            <h2 id="sts-rapport" class="vs-section-titre">"Rapport de lecture"</h2>
            <p>
                "UAI du fichier : "<strong>{uai}</strong>" · année : "<strong>{annee}</strong>" · "
                {if r.uai_confirmee { "UAI conforme à votre établissement." } else { "UAI non vérifiable (voir les notes)." }}
            </p>
            <ul class="pile">
                <li>"Individus lus : "<strong>{r.nb_individus_lus}</strong></li>
                <li>"Sans nom (ignorés) : "<strong>{r.nb_sans_nom}</strong></li>
                <li>"Doublons dans le fichier (ignorés) : "<strong>{r.nb_doublons_ignores}</strong></li>
                <li>"Individus ayant un homonyme dans le fichier : "<strong>{r.nb_homonymes_dans_le_fichier}</strong></li>
                {r.par_type.iter().map(|t| view! { <li>{format!("Type « {} » : {}", t.type_individu, t.nombre)}</li> }).collect_view()}
            </ul>
            {r.notes.iter().map(|n| view! { <Alerte niveau=Niveau::Info titre=n.clone()/> }).collect_view()}
            {(!r.avertissements.is_empty()).then(|| view! {
                <h3>"À vérifier"</h3>
                <ul class="pile">
                    {r.avertissements.iter().map(|a| view! { <li>{a.message.clone()}{a.id_sts.clone().map(|i| format!(" (ID STS {i})"))}</li> }).collect_view()}
                </ul>
            })}
            {(masques > 0).then(|| view! { <p>{format!("{masques} autre(s) avertissement(s) non détaillé(s).")}</p> })}
        </section>
        <section class="fgc-section" aria-labelledby="sts-apercu">
            <h2 id="sts-apercu" class="vs-section-titre">"Aperçu : ce qui sera enregistré"</h2>
            <p><strong>{nb_nouveaux}</strong>" agent(s) à créer · "<strong>{nb_a_trancher}</strong>" à trancher (non créés)"</p>
            {detail.is_empty().then(|| view! { <EtatVide titre="Rien à trancher" message="Aucun individu n'a de correspondance ni d'homonyme."/> })}
            {detail.into_iter().map(|l| {
                let motif = raison(&l);
                view! {
                    <article class="pile carte">
                        <h3>{format!("{} {}", l.prenom.clone().unwrap_or_default(), l.nom)}" "<Badge libelle="À trancher".to_string() ton=TonEtat::Avertissement/></h3>
                        <p>{motif}</p>
                    </article>
                }
            }).collect_view()}
            {(cachees > 0).then(|| view! { <p>{format!("{cachees} autre(s) ligne(s) non affichée(s).")}</p> })}
            <p>"Les individus à trancher ne sont pas créés par cet import : créez-les ou rattachez-les depuis l'annuaire des personnels."</p>
            {valider_ok.then(|| view! {
                <div class="fgc-formulaire">
                    <Case id="sts-confirme" libelle=format!("J'ai relu le rapport : créer {nb_nouveaux} agent(s) maintenant") coche=confirme/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecr.en_cours desactive=Signal::derive(move || !confirme.get()) on_click=Callback::new(valider)>"Valider l'import"</Bouton>
                    </div>
                </div>
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::personnels::{CorrespondanceAgentDto, RapportStsDto};
    use uuid::Uuid;

    fn ligne(id: &str, statut: &str) -> LigneStsDto {
        LigneStsDto {
            id_sts: id.into(),
            type_individu: None,
            nom: "N".into(),
            prenom: None,
            statut: statut.into(),
            homonyme_dans_le_fichier: false,
            correspondances: vec![],
        }
    }

    fn apercu(lignes: Vec<LigneStsDto>, nouveaux: i32) -> ApercuStsDto {
        ApercuStsDto {
            rapport: RapportStsDto {
                uai: None,
                uai_confirmee: false,
                annee: None,
                nb_individus_lus: lignes.len() as i32,
                nb_sans_nom: 0,
                nb_doublons_ignores: 0,
                nb_homonymes_dans_le_fichier: 0,
                par_type: vec![],
                nb_avertissements: 0,
                avertissements: vec![],
                notes: vec![],
            },
            nb_nouveaux: nouveaux,
            nb_a_trancher: lignes.len() as i32 - nouveaux,
            lignes,
        }
    }

    #[test]
    fn seules_les_lignes_a_trancher_sont_detaillees() {
        let a = apercu(vec![ligne("1", "nouveau"), ligne("2", "a_trancher")], 1);
        let (v, cachees) = lignes_a_detailler(&a);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id_sts, "2");
        assert_eq!(cachees, 0);
    }

    #[test]
    fn affichage_borne() {
        let a = apercu(
            (0..250)
                .map(|i| ligne(&i.to_string(), "a_trancher"))
                .collect(),
            0,
        );
        let (v, cachees) = lignes_a_detailler(&a);
        assert_eq!(v.len(), LIGNES_AFFICHEES);
        assert_eq!(cachees, 150);
    }

    #[test]
    fn raison_lisible() {
        let mut l = ligne("1", "a_trancher");
        l.homonyme_dans_le_fichier = true;
        l.correspondances = vec![CorrespondanceAgentDto {
            personne_id: Uuid::nil(),
            nom: "N".into(),
            prenom: None,
            email_masque: None,
            raison: "identite".into(),
            a_un_compte: false,
            est_agent: true,
        }];
        let r = raison(&l);
        assert!(r.contains("homonyme") && r.contains("1 agent(s)"), "{r}");
    }

    #[test]
    fn validation_seulement_s_il_y_a_des_nouveaux() {
        assert!(peut_valider(&apercu(vec![], 2)));
        assert!(!peut_valider(&apercu(vec![], 0)));
    }
}
