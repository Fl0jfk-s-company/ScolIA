//! Convention d'un dossier (STG-190 à STG-241) : valider la préconvention, suivre les signatures une à une, renvoyer un
//! lien, enregistrer un papier signé, ouvrir le PDF. Le serveur décide de tout ; l'écran affiche ses refus.

use ent_types::stages::{
    ControlePapierBody, ConventionStageSuiviDto, EnvoisConventionDto, PapierConventionBody,
    RelanceConventionBody, SignataireConventionDto, SignerEtablissementBody, StageDto,
    ValiderStageBody,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, Niveau, Selection, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::fichier::lire_scan;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Libellé et couleur de l'état d'une signature.
pub fn etat_signature(s: &SignataireConventionDto) -> (&'static str, TonEtat) {
    match s.etat.as_str() {
        "signe" => ("Signé", TonEtat::Ok),
        "papier_depose" => ("Papier reçu, à contrôler", TonEtat::Neutre),
        "invite" if s.requis => ("En attente", TonEtat::Mal),
        "invite" => ("Facultatif", TonEtat::Neutre),
        "attendu" => ("Pas encore invité", TonEtat::Neutre),
        "refuse" => ("Refusé", TonEtat::Mal),
        _ => ("Retiré", TonEtat::Neutre),
    }
}

/// Compte rendu d'un envoi, dit à la personne qui l'a demandé.
pub fn phrase_envois(e: &EnvoisConventionDto) -> String {
    let partis = match e.envoyes {
        0 => "Aucun courriel envoyé.".to_string(),
        1 => "1 courriel envoyé.".to_string(),
        n => format!("{n} courriels envoyés."),
    };
    if e.sans_adresse.is_empty() {
        partis
    } else {
        format!(
            "{partis} Sans courriel (signature sur papier) : {}.",
            e.sans_adresse.join(", ")
        )
    }
}

#[component]
pub fn Convention(d: StageDto, peut: Signal<bool>, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let version = d.version;
    match d.etat.as_str() {
        "a_valider" => view! { {move || peut.get().then(|| view! { <Validation id=id version=version ecriture=ecriture/> })} }.into_any(),
        "a_signer" | "signe" | "en_cours" | "termine" => view! { <Suivi id=id peut=peut ecriture=ecriture/> }.into_any(),
        _ => ().into_any(),
    }
}

#[component]
fn Validation(id: Uuid, version: i32, ecriture: Ecriture) -> impl IntoView {
    let chefs =
        LocalResource::new(|| async { session::client().stages_signataires_etablissement().await });
    let choisi = RwSignal::new(String::new());
    let valider = move |_| {
        let corps = ValiderStageBody {
            version,
            signataire_agent_id: Uuid::parse_str(&choisi.get()).ok(),
        };
        ecriture.lancer(async move {
            let e = session::client().stages_valider(id, &corps).await?;
            Ok(format!("Convention émise. {}", phrase_envois(&e)))
        });
    };
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-validation">
            <h2 id="stg-h-validation">"Valider et lancer les signatures"</h2>
            <p>"La convention est produite en PDF, puis chaque partie reçoit son lien personnel par courriel. L'établissement signe en dernier."</p>
            {move || match chefs.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| chefs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <Alerte niveau=Niveau::Avertissement titre="Aucun chef d'établissement : créez la fiche personnel d'un compte de direction."/>
                }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> = l.iter().map(|s| (s.agent_id.to_string(), s.nom.clone())).collect();
                    if choisi.get_untracked().is_empty() {
                        choisi.set(options[0].0.clone());
                    }
                    view! {
                        <Selection id="stg-chef" libelle="Signe pour l'établissement" valeur=choisi options=options/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Valider et envoyer aux signatures"</Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Suivi(id: Uuid, peut: Signal<bool>, ecriture: Ecriture) -> impl IntoView {
    let convention =
        LocalResource::new(move || async move { session::client().stages_convention(id).await });
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-convention">
            <h2 id="stg-h-convention">"Convention et signatures"</h2>
            {move || match convention.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la convention…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| convention.refetch())/> }.into_any(),
                Some(Ok(c)) if c.etat == "aucune" => view! { <p class="texte-attenue">"Aucune convention émise pour ce dossier."</p> }.into_any(),
                Some(Ok(c)) => view! { <Signatures id=id c=c peut=peut ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Signatures(
    id: Uuid,
    c: ConventionStageSuiviDto,
    peut: Signal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let a_signer = c.etat == "a_signer";
    let numero = c.numero.clone().unwrap_or_default();
    let ouvrir = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().stages_convention_pdf(id).await?;
            enregistrer_telechargement("convention-de-stage.pdf", "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Convention téléchargée.".to_string())
        });
    };
    let relancer = move |signataire_id: Option<Uuid>| {
        ecriture.lancer(async move {
            let e = session::client()
                .stages_relancer(id, &RelanceConventionBody { signataire_id })
                .await?;
            Ok(phrase_envois(&e))
        });
    };
    let en_attente: Vec<SignataireConventionDto> = c
        .signataires
        .iter()
        .filter(|s| s.etat == "invite")
        .cloned()
        .collect();
    let je_signe = c.je_signe;
    let autres_restent = c.signataires.iter().any(|s| {
        s.requis
            && s.role != "etablissement"
            && matches!(s.etat.as_str(), "attendu" | "invite" | "papier_depose")
    });
    let signer = move |_| {
        ecriture.lancer(async move {
            let defi = session::client().stages_signature_defi(id).await?;
            let credential = crate::noyau::webauthn::signer_defi(&defi.options)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            let corps = SignerEtablissementBody {
                defi_id: defi.defi_id,
                credential,
            };
            session::client()
                .stages_signature_etablissement(id, &corps)
                .await?;
            Ok("Convention signée pour l'établissement.".to_string())
        });
    };
    view! {
        {(je_signe && autres_restent).then(|| view! {
            <p>"Vous signerez pour l'établissement en dernier, quand les autres signatures seront arrivées."</p>
        })}
        {(je_signe && !autres_restent).then(|| view! {
            <p>"C'est à vous de signer pour l'établissement. Lisez la convention, puis confirmez avec votre passkey."</p>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer)>"Signer pour l'établissement"</Bouton>
        })}
        <p>
            {format!("N° {numero} · ")}
            {if a_signer { "en cours de signature" } else { "signée par toutes les parties" }}
        </p>
        <ul class="stg-liste">
            {c.signataires.iter().map(|s| {
                let (libelle, ton) = etat_signature(s);
                let sid = s.id;
                let relancable = a_signer && s.etat == "invite" && s.contact.is_some()
                    && !(autres_restent && s.role == "etablissement");
                view! {
                    <li class="stg-carte">
                        <strong>{s.nom.clone()}</strong>{format!(" · {}", s.libelle)}" "
                        <Badge libelle=libelle.to_string() ton=ton/>
                        <span class="texte-attenue">{match &s.contact {
                            Some(x) => format!(" · {x}"),
                            None => " · aucun courriel : signature sur papier".to_string(),
                        }}</span>
                        {
                            let depose = a_signer && s.etat == "papier_depose";
                            move || (depose && peut.get()).then(|| view! { <Controle id=id signataire=sid ecriture=ecriture/> })
                        }
                        {move || (relancable && peut.get()).then(|| view! {
                            " "<Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                on_click=Callback::new(move |_| relancer(Some(sid)))>"Renvoyer le lien"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        <div class="stg-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(ouvrir)>"Télécharger la convention"</Bouton>
            {move || (a_signer && peut.get()).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| relancer(None))>"Relancer tous ceux qui n'ont pas signé"</Bouton>
            })}
        </div>
        {
            let en_attente = StoredValue::new(en_attente);
            move || (a_signer && peut.get()).then(|| view! { <Papier id=id en_attente=en_attente.get_value() ecriture=ecriture/> })
        }
    }
}

/// Un scan déposé par le signataire : on le lit, puis on l'accepte ou on le refuse avec un motif.
#[component]
fn Controle(id: Uuid, signataire: Uuid, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let ouvrir = move |_| {
        ecriture.lancer(async move {
            let octets = session::client()
                .stages_papier_depose(id, signataire)
                .await?;
            let (mime, nom) = type_scan(&octets);
            enregistrer_telechargement(nom, mime, &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Document téléchargé.".to_string())
        });
    };
    let controler = move |accepte: bool| {
        if !accepte && motif.get_untracked().trim().chars().count() < 3 {
            ecriture
                .erreur
                .set(Some("Indiquez le motif du refus.".into()));
            return;
        }
        ecriture.lancer(async move {
            let corps = ControlePapierBody {
                accepte,
                motif: (!accepte).then(|| motif.get_untracked()),
            };
            session::client()
                .stages_papier_controle(id, signataire, &corps)
                .await?;
            Ok(if accepte {
                "Signature papier acceptée.".to_string()
            } else {
                "Document refusé. Renvoyez le lien pour qu'un autre soit déposé.".to_string()
            })
        });
    };
    view! {
        <div class="stg-actions">
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(ouvrir)>"Lire le document déposé"</Bouton>
            <Bouton taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| controler(true))>"Accepter"</Bouton>
            <label for=format!("stg-motif-{signataire}")>"Motif si refus"</label>
            <input type="text" id=format!("stg-motif-{signataire}") maxlength="500"
                prop:value=move || motif.get() on:input=move |e| motif.set(event_target_value(&e))/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| controler(false))>"Refuser"</Bouton>
        </div>
    }
}

/// Type d'un scan d'après ses premiers octets (PDF, JPEG ou PNG acceptés au dépôt).
fn type_scan(octets: &[u8]) -> (&'static str, &'static str) {
    if octets.starts_with(b"%PDF-") {
        ("application/pdf", "signature-papier.pdf")
    } else if octets.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", "signature-papier.jpg")
    } else {
        ("image/png", "signature-papier.png")
    }
}

#[component]
fn Papier(id: Uuid, en_attente: Vec<SignataireConventionDto>, ecriture: Ecriture) -> impl IntoView {
    let coches: Vec<(Uuid, RwSignal<bool>)> = en_attente
        .iter()
        .map(|s| (s.id, RwSignal::new(false)))
        .collect();
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let choix = StoredValue::new(coches.clone());
    let enregistrer = move |_| {
        let signataires: Vec<Uuid> = choix
            .get_value()
            .iter()
            .filter(|(_, c)| c.get())
            .map(|(i, _)| *i)
            .collect();
        if signataires.is_empty() {
            ecriture.erreur.set(Some(
                "Cochez les personnes qui ont signé sur ce document.".into(),
            ));
            return;
        }
        let Some(input) = champ.get() else { return };
        ecriture.lancer(async move {
            let fichier_base64 = lire_scan(input)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            session::client()
                .stages_papier(
                    id,
                    &PapierConventionBody {
                        signataires,
                        fichier_base64,
                    },
                )
                .await?;
            Ok("Signature papier enregistrée.".to_string())
        });
    };
    view! {
        <fieldset class="stg-groupe">
            <legend>"Enregistrer une signature sur papier"</legend>
            <p>"Un même scan vaut pour toutes les personnes cochées."</p>
            {en_attente.iter().zip(coches).map(|(s, (_, coche))| view! {
                <Case id=format!("stg-papier-{}", s.id) libelle=format!("{} ({})", s.nom, s.libelle) coche=coche/>
            }).collect_view()}
            <label for="stg-scan">"Scan signé (PDF, JPEG ou PNG, 15 Mo au plus)"</label>" "
            <input type="file" id="stg-scan" accept="application/pdf,image/jpeg,image/png" node_ref=champ/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer la signature"</Bouton>
        </fieldset>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envois_dits_en_clair() {
        let e = EnvoisConventionDto {
            envoyes: 2,
            sans_adresse: vec!["Léa".into()],
        };
        assert_eq!(
            phrase_envois(&e),
            "2 courriels envoyés. Sans courriel (signature sur papier) : Léa."
        );
        assert_eq!(
            phrase_envois(&EnvoisConventionDto::default()),
            "Aucun courriel envoyé."
        );
    }
}
