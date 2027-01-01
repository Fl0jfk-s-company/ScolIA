//! **Secrétariat des bulletins** (socle 21, lot V15 ; `21_EVALUATIONS.md` §17.15, EVA-244 à EVA-255, règles R-V39,
//! R-V47, R-N51).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Contrôle avant publication, publication programmée, lots d'impression, registre annuel | `/web/evaluations/secretariat` | secrétariat (`bulletins.publier` ou `livrets.exporter`) ; la programmation : direction (`bulletins.publier`) |
//! | Guichet : archives, qui peut recevoir un document, duplicata, dossier de transfert | `/web/evaluations/guichet-bulletins` | idem |
//!
//! Règles d'écran : **aucun motif de protection n'est jamais affiché** (EVA-244, R-N51) : le guichet dit seulement qui
//! peut recevoir un document et la conduite à tenir ; un duplicata se demande **après** avoir lu le guichet, et le
//! serveur relit le demandeur à l'instant (refus neutre sinon) ; un lot ne nomme jamais un destinataire écarté ; un
//! élève à confidentialité renforcée est compté sans être nommé ; aucune page n'est bloquée côté client sur l'absence
//! d'un droit (le serveur répond 403, `ErreurChargement` l'affiche).

pub mod modele;

use chrono::Utc;
use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v15::{
    ControleBulletinsDto, DuplicataBody, EleveArchiveDto, GuichetEleveDto, LotImpressionDto,
    NonOuvertBulletinDto, ProgrammationDto, ProgrammerPublicationBody, RegistreBody, RegistreDto,
    RemiseBulletinBody,
};
use ent_web_api::{ApiError, ClasseApi};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_complete, date_heure_paris, date_longue};
use modele::{
    annulable, dua_depuis_choix, instant_programme, libelle_echec, libelle_nature, libelle_statut,
    lignes_par_eleve, motif_annulation, nom_fichier, phrase_controle, phrase_lot, programmable,
    remise_main_propre,
};

const MENTION_PROTECTION: &str = "Aucun motif de protection n'est affiché ici : en cas de doute, ne rien remettre ni communiquer et voir la direction.";

/// Enregistre un PDF reçu ; l'échec devient une erreur affichée par l'écriture.
fn sauver_pdf(nom: &str, octets: &[u8]) -> Result<(), ApiError> {
    enregistrer_telechargement(nom, "application/pdf", octets).map_err(ApiError::Invalide)
}

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.last())
        .map(|p| p.id.to_string())
        .unwrap_or_default()
}

// ═══════════════════════════════════ Secrétariat : classe et période ═══════════════════════════════════

#[component]
pub fn PageSecretariat() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let classes = client.classes(aujourdhui()).await?;
        let periodes = client.periodes_notes().await?;
        Ok::<_, ApiError>((classes, periodes))
    });
    view! {
        <Title text="Secrétariat des bulletins"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Secrétariat des bulletins".to_string()
            sous_titre="Contrôler, programmer la mise en ligne, préparer l'impression papier et conserver le registre de l'année.".to_string()
        />
        <p class="texte-attenue">{MENTION_PROTECTION}</p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des classes et des périodes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
            }.into_any(),
            Some(Ok((c, _))) if c.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Aucune classe n'est visible pour vous."/>
            }.into_any(),
            Some(Ok((_, p))) if p.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok((c, p))) => view! { <ChoixClassePeriode classes=c periodes=p/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixClassePeriode(classes: Vec<ClasseApi>, periodes: Vec<PeriodeNotesDto>) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let options_classes: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir une classe…".to_string()))
            .chain(
                classes
                    .iter()
                    .map(|c| (c.id.to_string(), c.libelle.clone())),
            )
            .collect();
    let options_periodes: Vec<(String, String)> = periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect();
    let annees = StoredValue::new(
        classes
            .iter()
            .map(|c| (c.id.to_string(), c.annee_id))
            .collect::<Vec<_>>(),
    );
    view! {
        <div class="evs-ligne">
            <Selection id="evs-classe".to_string() libelle="Classe".to_string() valeur=classe options=options_classes/>
            <Selection id="evs-periode".to_string() libelle="Période".to_string() valeur=periode options=options_periodes/>
        </div>
        {move || {
            let c = Uuid::parse_str(&classe.get()).ok();
            let p = Uuid::parse_str(&periode.get()).ok();
            let a = annees.get_value().into_iter().find(|(id, _)| *id == classe.get()).map(|(_, a)| a);
            match (c, p, a) {
                (Some(c), Some(p), Some(a)) => view! { <ZoneClasse classe=c periode=p annee=a/> }.into_any(),
                _ => view! {
                    <EtatVide titre="Choisissez une classe" message="Les contrôles et les lots se préparent pour une classe et une période."/>
                }.into_any(),
            }
        }}
    }
}

#[component]
fn ZoneClasse(classe: Uuid, periode: Uuid, annee: Uuid) -> impl IntoView {
    let controle = RwSignal::new(None::<ControleBulletinsDto>);
    view! {
        <Controle classe=classe periode=periode controle=controle/>
        <Programmation classe=classe periode=periode controle=controle/>
        <NonOuverts classe=classe periode=periode/>
        <Lots classe=classe periode=periode/>
        <Registre classe=classe annee=annee/>
    }
}

// ═══════════════════════════════════ Contrôle avant publication ═══════════════════════════════════

#[component]
fn Controle(
    classe: Uuid,
    periode: Uuid,
    controle: RwSignal<Option<ControleBulletinsDto>>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let lancer = move |_| {
        ecriture.lancer(async move {
            let d = session::client().eva15_controler(classe, periode).await?;
            let message = phrase_controle(&d);
            controle.set(Some(d));
            Ok(message)
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="evs-controle">
            <h2 id="evs-controle">"Contrôle avant publication"</h2>
            <p class="texte-attenue">
                "Rien n'est publié : le contrôle vérifie, élève par élève, les moyennes, les appréciations et les destinataires. \
                 Un point bloquant empêche la programmation."
            </p>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(lancer)>
                "Lancer le contrôle"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || controle.get().map(|c| view! { <ResultatControle c=c/> })}
        </section>
    }
}

#[component]
fn ResultatControle(c: ControleBulletinsDto) -> impl IntoView {
    let phrase = phrase_controle(&c);
    let realise = date_heure_paris(c.realise_le);
    let groupes = lignes_par_eleve(&c);
    let ton = if c.nb_bloquants > 0 {
        TonEtat::Mal
    } else if c.nb_avertissements > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    };
    let verdict = if c.nb_bloquants > 0 {
        "À corriger avant publication"
    } else if c.nb_avertissements > 0 {
        "Publiable, avec des avertissements"
    } else {
        "Prêt à publier"
    };
    view! {
        <p><Badge libelle=verdict.to_string() ton=ton/>" "{phrase}</p>
        <p class="texte-attenue">{format!("Contrôle réalisé le {realise}. Il reste valable tant que les bulletins ne sont pas régénérés.")}</p>
        {if groupes.is_empty() {
            ().into_any()
        } else {
            view! {
                <table class="ui-tableau evs-tableau">
                    <caption class="ui-sr">"Points relevés par le contrôle, élève par élève"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Élève"</th>
                            <th scope="col">"Gravité"</th>
                            <th scope="col">"Point relevé"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {groupes.into_iter().flat_map(|(nom, lignes)| {
                            lignes.into_iter().map(move |l| {
                                let bloquant = l.gravite == "bloquant";
                                let detail = l.detail.clone().map(|d| format!(" — {d}")).unwrap_or_default();
                                view! {
                                    <tr>
                                        <th scope="row">{nom.clone()}</th>
                                        <td>
                                            <Badge
                                                libelle=if bloquant { "Bloquant" } else { "Avertissement" }.to_string()
                                                ton=if bloquant { TonEtat::Mal } else { TonEtat::Avertissement }
                                            />
                                        </td>
                                        <td>{format!("{}{detail}", l.libelle)}</td>
                                    </tr>
                                }
                            }).collect::<Vec<_>>()
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any()
        }}
    }
}

// ═══════════════════════════════════ Publication programmée ═══════════════════════════════════

#[component]
fn Programmation(
    classe: Uuid,
    periode: Uuid,
    controle: RwSignal<Option<ControleBulletinsDto>>,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move {
            session::client()
                .eva15_programmations(classe, periode)
                .await
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let remise = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let programmer = move |_| {
        let Some(c) = controle.get_untracked() else {
            erreur.set(Some("Lancez d'abord le contrôle.".to_string()));
            return;
        };
        if !programmable(&c) {
            erreur.set(Some("Le contrôle relève des points bloquants.".to_string()));
            return;
        }
        let instant =
            match instant_programme(&jour.get_untracked(), &heure.get_untracked(), Utc::now()) {
                Ok(i) => i,
                Err(m) => {
                    erreur.set(Some(m));
                    return;
                }
            };
        let remise_le = match remise_main_propre(&remise.get_untracked()) {
            Ok(r) => r,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        let corps = ProgrammerPublicationBody {
            classe_id: classe,
            periode_id: periode,
            controle_id: c.id,
            publier_a: instant,
            remise_main_propre_le: remise_le,
        };
        ecriture.lancer(async move {
            let p = session::client().eva15_programmer(&corps).await?;
            Ok(format!(
                "Mise en ligne programmée le {}.",
                date_heure_paris(p.publier_a)
            ))
        });
    };
    let a_annuler = RwSignal::new(None::<Uuid>);
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur_motif = RwSignal::new(None::<String>);
    let confirmer_annulation = move |_| {
        let Some(id) = a_annuler.get_untracked() else {
            return;
        };
        match motif_annulation(&motif.get_untracked()) {
            Err(m) => erreur_motif.set(Some(m)),
            Ok(m) => {
                erreur_motif.set(None);
                ouvert.set(false);
                motif.set(String::new());
                ecriture.lancer(async move {
                    session::client().eva15_annuler(id, &m).await?;
                    Ok("Programmation annulée.".to_string())
                });
            }
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="evs-prog">
            <h2 id="evs-prog">"Publication programmée"</h2>
            <p class="texte-attenue">
                "Les bulletins sont publiés à l'heure choisie (heure de Paris), à partir du dernier contrôle. \
                 Le serveur relit à ce moment le droit de publier, l'état de la période et la fraîcheur du contrôle. \
                 Réservé à la direction."
            </p>
            <div class="evs-ligne">
                <ChampTexte id="evs-jour".to_string() libelle="Jour de mise en ligne".to_string() valeur=jour genre="date" requis=true/>
                <ChampTexte id="evs-heure".to_string() libelle="Heure".to_string() valeur=heure genre="time" requis=true/>
                <ChampTexte
                    id="evs-remise".to_string()
                    libelle="Remise en main propre le (facultatif)".to_string()
                    valeur=remise
                    genre="date"
                    aide="Seulement une information : elle n'empêche pas la mise en ligne.".to_string()
                />
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton
                variante=Variante::Primaire
                en_cours=ecriture.en_cours
                desactive=Signal::derive(move || controle.get().is_none_or(|c| !programmable(&c)))
                on_click=Callback::new(programmer)
            >
                "Programmer la mise en ligne"
            </Bouton>
            {move || controle.get().is_none().then(|| view! {
                <p class="texte-attenue">"Lancez d'abord le contrôle : la programmation s'appuie sur lui."</p>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des programmations…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune programmation pour cette classe et cette période."</p>
                }.into_any(),
                Some(Ok(l)) => view! { <TableProgrammations l=l a_annuler=a_annuler ouvert=ouvert/> }.into_any(),
            }}
            <Dialogue ouvert=ouvert titre="Annuler la programmation".to_string() id="evs-annuler".to_string()>
                <ZoneTexte
                    id="evs-motif".to_string()
                    libelle="Motif de l'annulation".to_string()
                    valeur=motif
                    requis=true
                    erreur=Signal::derive(move || erreur_motif.get())
                />
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                        "Garder la programmation"
                    </Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(confirmer_annulation)>
                        "Annuler la programmation"
                    </Bouton>
                </div>
            </Dialogue>
        </section>
    }
}

#[component]
fn TableProgrammations(
    l: Vec<ProgrammationDto>,
    a_annuler: RwSignal<Option<Uuid>>,
    ouvert: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <table class="ui-tableau evs-tableau">
            <caption class="ui-sr">"Programmations de mise en ligne"</caption>
            <thead>
                <tr>
                    <th scope="col">"Mise en ligne"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Détail"</th>
                    <th scope="col"><span class="ui-sr">"Actions"</span></th>
                </tr>
            </thead>
            <tbody>
                {l.into_iter().map(|p| {
                    let ton = match p.statut.as_str() {
                        "executee" => TonEtat::Ok,
                        "echouee" => TonEtat::Mal,
                        "programmee" => TonEtat::Info,
                        _ => TonEtat::Neutre,
                    };
                    let detail = match p.statut.as_str() {
                        "executee" => p.nb_publies.map(|n| format!("{n} bulletin(s) publié(s)")).unwrap_or_default(),
                        "echouee" => p.echec_code.as_deref().map(|c| format!("Rien n'a été publié : {}.", libelle_echec(c))).unwrap_or_default(),
                        _ => p.remise_main_propre_le.map(|d| format!("Remise en main propre le {}", date_longue(d))).unwrap_or_default(),
                    };
                    let id = p.id;
                    let peut = annulable(&p);
                    view! {
                        <tr>
                            <th scope="row">{date_heure_paris(p.publier_a)}</th>
                            <td><Badge libelle=libelle_statut(&p.statut).to_string() ton=ton/></td>
                            <td>{detail}</td>
                            <td>
                                {peut.then(|| view! {
                                    <Bouton
                                        variante=Variante::Secondaire
                                        on_click=Callback::new(move |_| {
                                            a_annuler.set(Some(id));
                                            ouvert.set(true);
                                        })
                                    >
                                        "Annuler"
                                    </Bouton>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ Bulletins non ouverts ═══════════════════════════════════

#[component]
fn NonOuverts(classe: Uuid, periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().eva15_non_ouverts(classe, periode).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let relancer = move |_| {
        ecriture.lancer(async move {
            let r = session::client().eva15_relancer(classe, periode).await?;
            Ok(match r.relances {
                0 => "Personne à relancer : le délai de sept jours n'est pas écoulé ou la relance est déjà partie.".to_string(),
                n => format!("{n} relance(s) envoyée(s)."),
            })
        });
    };
    let remis = Callback::new(move |(bulletin, qualite, user): (Uuid, String, Uuid)| {
        let b = RemiseBulletinBody {
            qualite,
            user_id: Some(user),
            remis_le: aujourdhui(),
        };
        ecriture.lancer(async move {
            session::client().eva15_remise(bulletin, &b).await?;
            Ok("Remise en main propre enregistrée.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="evs-non-ouverts">
            <h2 id="evs-non-ouverts">"Bulletins non ouverts"</h2>
            <p class="texte-attenue">
                "Les destinataires en ligne qui n'ont pas encore lu le bulletin publié. La relance part sept jours après \
                 la publication, une fois par semaine au plus, sans note ni appréciation."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Recherche des bulletins non ouverts…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(d)) => view! {
                    {(d.masques > 0).then(|| view! {
                        <p class="texte-attenue">{format!("{} destinataire(s) d'élèves à confidentialité renforcée, non nommés.", d.masques)}</p>
                    })}
                    {if d.lignes.is_empty() {
                        view! { <p class="texte-attenue">"Aucun bulletin publié en attente d'ouverture."</p> }.into_any()
                    } else {
                        view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(relancer)>
                                "Relancer"
                            </Bouton>
                            <TableNonOuverts lignes=d.lignes remis=remis/>
                        }.into_any()
                    }}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn TableNonOuverts(
    lignes: Vec<NonOuvertBulletinDto>,
    remis: Callback<(Uuid, String, Uuid)>,
) -> impl IntoView {
    view! {
        <table class="ui-tableau evs-tableau">
            <caption class="ui-sr">"Bulletins non ouverts par destinataire"</caption>
            <thead>
                <tr>
                    <th scope="col">"Élève"</th>
                    <th scope="col">"Destinataire"</th>
                    <th scope="col">"Publié depuis"</th>
                    <th scope="col"><span class="ui-sr">"Actions"</span></th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|l| {
                    let nom = modele::nom_complet(&l.eleve_prenom, &l.eleve_nom);
                    let (bulletin, qualite, user) =
                        (l.bulletin_id, l.qualite.clone(), l.destinataire_user_id);
                    view! {
                        <tr>
                            <th scope="row">{nom}</th>
                            <td>{l.destinataire}{if l.qualite == "eleve" { " (élève)" } else { " (responsable)" }}</td>
                            <td>{format!("{} jour(s)", l.jours)}</td>
                            <td>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| remis.run((bulletin, qualite.clone(), user)))>
                                    "Remis en main propre"
                                </Bouton>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ Lots d'impression ═══════════════════════════════════

#[component]
fn Lots(classe: Uuid, periode: Uuid) -> impl IntoView {
    let nature = RwSignal::new("initial".to_string());
    let lot = RwSignal::new(None::<LotImpressionDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let preparer = move |_| {
        let n = nature.get_untracked();
        ecriture.lancer(async move {
            let d = session::client().eva15_lot(classe, periode, &n).await?;
            let m = phrase_lot(&d);
            lot.set(Some(d));
            Ok(m)
        });
    };
    let options = vec![
        ("initial".to_string(), libelle_nature("initial").to_string()),
        (
            "rectificatif".to_string(),
            libelle_nature("rectificatif").to_string(),
        ),
    ];
    let ecriture_releves = Ecriture::nouveau(Callback::new(|_| {}));
    let releves = move |_| {
        ecriture_releves.lancer(async move {
            let octets = session::client().eva15_releves(classe, periode).await?;
            sauver_pdf(&nom_fichier("releves", classe), &octets)?;
            Ok("Relevés enregistrés.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="evs-releves">
            <h2 id="evs-releves">"Relevés de notes de la classe"</h2>
            <p class="texte-attenue">"Un élève par page, notes publiées seulement : pour une rencontre parents-professeurs."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture_releves.en_cours on_click=Callback::new(releves)>
                "Imprimer les relevés (PDF)"
            </Bouton>
            <RetourEcriture ecriture=ecriture_releves/>
        </section>
        <section class="classe-section" aria-labelledby="evs-lots">
            <h2 id="evs-lots">"Lot d'impression papier"</h2>
            <p class="texte-attenue">
                "Un envoi par personne, ou par foyer à la même adresse : deux foyers ne partagent jamais une enveloppe. \
                 Les destinataires sont relus à l'instant : celui qui ne peut plus recevoir de courrier est écarté, sans être nommé."
            </p>
            <Selection id="evs-nature".to_string() libelle="Nature du lot".to_string() valeur=nature options=options/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(preparer)>
                "Préparer le lot"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || lot.get().map(|l| view! { <ResultatLot l=l/> })}
        </section>
    }
}

#[component]
fn ResultatLot(l: LotImpressionDto) -> impl IntoView {
    let phrase = phrase_lot(&l);
    let vide = l.enveloppes.is_empty();
    let id = l.id;
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let bordereau = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().eva15_fichier("lot", id).await?;
            sauver_pdf(&nom_fichier("bordereau", id), &octets)?;
            Ok("Bordereau enregistré.".to_string())
        });
    };
    let a_imprimer = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().eva15_impression_lot(id).await?;
            sauver_pdf(&nom_fichier("bulletins-a-imprimer", id), &octets)?;
            Ok("Fichier à imprimer enregistré.".to_string())
        });
    };
    view! {
        <p>{phrase}</p>
        // Rien à imprimer : ni bordereau vide ni fichier vide à enregistrer.
        {if vide {
            view! { <p>"Aucun bulletin à imprimer dans ce lot."</p> }.into_any()
        } else {
            view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(bordereau)>
                    "Enregistrer le bordereau (PDF)"
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(a_imprimer)>
                    "Enregistrer tous les bulletins à imprimer (PDF)"
                </Bouton>
            }
            .into_any()
        }}
        <RetourEcriture ecriture=ecriture/>
        {if l.enveloppes.is_empty() {
            ().into_any()
        } else {
            view! {
                <table class="ui-tableau evs-tableau">
                    <caption class="ui-sr">"Enveloppes du lot, triées par adresse"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"N°"</th>
                            <th scope="col">"Destinataires"</th>
                            <th scope="col">"Adresse"</th>
                            <th scope="col">"Bulletins"</th>
                            <th scope="col">"Pages"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.enveloppes.into_iter().map(|e| view! {
                            <tr>
                                <th scope="row">{e.rang}</th>
                                <td>{e.destinataires.join(", ")}</td>
                                <td>{e.adresse}</td>
                                <td>{e.bulletins.join(", ")}</td>
                                <td>{e.pages}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any()
        }}
    }
}

// ═══════════════════════════════════ Registre annuel ═══════════════════════════════════

#[component]
fn Registre(classe: Uuid, annee: Uuid) -> impl IntoView {
    let dua = RwSignal::new("50".to_string());
    let registre = RwSignal::new(None::<RegistreDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let constituer = move |_| {
        let corps = RegistreBody {
            annee_id: annee,
            classe_id: classe,
            dua_ans: dua_depuis_choix(&dua.get_untracked()),
        };
        ecriture.lancer(async move {
            let r = session::client().eva15_registre(&corps).await?;
            let m = format!(
                "Registre constitué : version {}, {} bulletin(s).",
                r.version, r.nb_bulletins
            );
            registre.set(Some(r));
            Ok(m)
        });
    };
    let options = vec![
        ("50".to_string(), "50 ans (par défaut)".to_string()),
        (
            "10".to_string(),
            "10 ans (registre matricule complet)".to_string(),
        ),
    ];
    view! {
        <section class="classe-section" aria-labelledby="evs-registre">
            <h2 id="evs-registre">"Registre annuel de la classe"</h2>
            <p class="texte-attenue">
                "Index des bulletins publiés de l'année, chaque pièce référencée par son empreinte. \
                 Reconstituer le registre crée une nouvelle version."
            </p>
            <Selection id="evs-dua".to_string() libelle="Durée de conservation".to_string() valeur=dua options=options/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(constituer)>
                "Constituer le registre"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
            {move || registre.get().map(|r| view! { <ResultatRegistre r=r/> })}
        </section>
    }
}

#[component]
fn ResultatRegistre(r: RegistreDto) -> impl IntoView {
    let id = r.id;
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let enregistrer = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().eva15_fichier("registre", id).await?;
            sauver_pdf(&nom_fichier("registre", id), &octets)?;
            Ok("Registre enregistré.".to_string())
        });
    };
    view! {
        <p>
            {format!(
                "Version {} : {} bulletin(s), conservés jusqu'au {} ({} ans).",
                r.version, r.nb_bulletins, date_longue(r.conserver_jusqu_au), r.dua_ans
            )}
        </p>
        <p class="texte-attenue">{format!("Empreinte : {}", r.empreinte)}</p>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
            "Enregistrer l'index (PDF)"
        </Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

// ═══════════════════════════════════ Guichet et archives ═══════════════════════════════════

#[component]
pub fn PageGuichet() -> impl IntoView {
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let naissance = RwSignal::new(String::new());
    let ine = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultats = RwSignal::new(None::<Vec<EleveArchiveDto>>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let chercher = move |_| {
        let corps = match modele::corps_recherche(
            &nom.get_untracked(),
            &prenom.get_untracked(),
            &naissance.get_untracked(),
            &ine.get_untracked(),
        ) {
            Ok(c) => c,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        resultats.set(None);
        ecriture.lancer(async move {
            let l = session::client().eva15_archives(&corps).await?;
            let m = match l.len() {
                0 => "Aucun élève trouvé.".to_string(),
                1 => "1 élève trouvé.".to_string(),
                n => format!("{n} élèves trouvés."),
            };
            resultats.set(Some(l));
            Ok(m)
        });
    };
    view! {
        <Title text="Guichet des bulletins"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Guichet des bulletins".to_string()
            sous_titre="Retrouver un bulletin archivé, voir qui peut recevoir un document, délivrer un duplicata ou un dossier de transfert.".to_string()
        />
        <p class="texte-attenue">{MENTION_PROTECTION}</p>
        <section class="classe-section" aria-labelledby="evs-recherche">
            <h2 id="evs-recherche">"Rechercher dans les archives"</h2>
            <p class="texte-attenue">
                "Au moins un critère. Les élèves partis sont inclus ; seules les versions publiées sont listées. \
                 Chaque recherche est enregistrée par le nom des critères, jamais par leur valeur. Cinquante résultats au plus."
            </p>
            <div class="evs-ligne">
                <ChampTexte id="evg-nom".to_string() libelle="Nom".to_string() valeur=nom autocomplete="off"/>
                <ChampTexte id="evg-prenom".to_string() libelle="Prénom".to_string() valeur=prenom autocomplete="off"/>
                <ChampTexte id="evg-naissance".to_string() libelle="Date de naissance".to_string() valeur=naissance genre="date"/>
                <ChampTexte id="evg-ine".to_string() libelle="INE".to_string() valeur=ine autocomplete="off"/>
            </div>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(chercher)>
                "Rechercher"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
        {move || resultats.get().map(|l| {
            if l.is_empty() {
                view! { <EtatVide titre="Aucun élève trouvé" message="Aucune archive ne correspond à ces critères."/> }.into_any()
            } else {
                l.into_iter().map(|e| view! { <EleveArchive e=e/> }).collect_view().into_any()
            }
        })}
    }
}

#[component]
fn EleveArchive(e: EleveArchiveDto) -> impl IntoView {
    let eleve = e.eleve_id;
    let titre = modele::nom_complet(&e.prenom, &e.nom);
    let naissance = e
        .date_naissance
        .map(|d| format!("né(e) le {}", date_complete(d)));
    let sortie = e
        .date_sortie
        .map(|d| format!("parti(e) le {}", date_complete(d)));
    let identite = [naissance, sortie]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    let guichet = RwSignal::new(None::<GuichetEleveDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let voir_guichet = move |_| {
        ecriture.lancer(async move {
            let g = session::client().eva15_guichet(eleve).await?;
            guichet.set(Some(g));
            Ok("Guichet consulté.".to_string())
        });
    };
    let transfert = move |_| {
        ecriture.lancer(async move {
            let octets = session::client().eva15_transfert(eleve).await?;
            sauver_pdf(&nom_fichier("transfert", eleve), &octets)?;
            Ok("Dossier de transfert enregistré.".to_string())
        });
    };
    let titre_id = format!("evg-eleve-{}", eleve.simple());
    let pour = titre_id.clone();
    view! {
        <section class="classe-section" aria-labelledby=pour>
            <h2 id=titre_id>{titre}</h2>
            <p class="texte-attenue">{identite}</p>
            <div class="evs-ligne">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(voir_guichet)>
                    "Qui peut recevoir un document ?"
                </Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(transfert)>
                    "Dossier de transfert (PDF)"
                </Bouton>
            </div>
            <p class="texte-attenue">
                "Le dossier de transfert n'est produit que pour un élève qui part, une fois ses notes publiées : le serveur le vérifie."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || guichet.get().map(|g| view! { <Guichet g=g/> })}
            <Bulletins eleve=eleve e=e.bulletins guichet=guichet/>
        </section>
    }
}

#[component]
fn Guichet(g: GuichetEleveDto) -> impl IntoView {
    view! {
        {g.restriction_non_rattachee.then(|| view! {
            <Alerte
                niveau=Niveau::Avertissement
                titre="Une restriction vise une personne non identifiée dans le dossier : ne rien remettre sans la direction.".to_string()
            />
        })}
        {if g.personnes.is_empty() {
            view! { <p class="texte-attenue">"Aucune personne liée à cet élève."</p> }.into_any()
        } else {
            view! {
                <ul class="evs-personnes">
                    {g.personnes.into_iter().map(|p| {
                        let nom = modele::nom_complet(p.prenom.as_deref().unwrap_or(""), &p.nom);
                        view! {
                            <li>
                                <strong>{nom}</strong>
                                " "
                                {if p.peut_recevoir {
                                    view! { <Badge libelle="Peut recevoir".to_string() ton=TonEtat::Ok/> }.into_any()
                                } else {
                                    view! { <Badge libelle="Ne rien remettre".to_string() ton=TonEtat::Mal/> }.into_any()
                                }}
                                {p.bandeau.map(|b| view! { <span class="texte-attenue">" "{b}</span> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
    }
}

#[component]
fn Bulletins(
    eleve: Uuid,
    e: Vec<ent_types::evaluations_v15::BulletinArchiveDto>,
    guichet: RwSignal<Option<GuichetEleveDto>>,
) -> impl IntoView {
    if e.is_empty() {
        return view! { <p class="texte-attenue">"Aucun bulletin publié."</p> }.into_any();
    }
    let demandeur = RwSignal::new("eleve".to_string());
    let id_demandeur = format!("evg-demandeur-{}", eleve.simple());
    // Un guichet relu peut retirer une personne : le demandeur revient à l'élève.
    Effect::new(move |_| {
        guichet.track();
        demandeur.set("eleve".to_string());
    });
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let duplicata = move |bulletin: Uuid| {
        let d = demandeur.get_untracked();
        let corps = match d.strip_prefix("p:").and_then(|id| Uuid::parse_str(id).ok()) {
            Some(p) => DuplicataBody {
                bulletin_id: bulletin,
                demandeur_qualite: "responsable".to_string(),
                demandeur_personne_id: Some(p),
            },
            None => DuplicataBody {
                bulletin_id: bulletin,
                demandeur_qualite: "eleve".to_string(),
                demandeur_personne_id: None,
            },
        };
        ecriture.lancer(async move {
            let octets = session::client().eva15_duplicata(&corps).await?;
            sauver_pdf(&nom_fichier("duplicata", bulletin), &octets)?;
            Ok("Duplicata enregistré.".to_string())
        });
    };
    view! {
        <table class="ui-tableau evs-tableau">
            <caption class="ui-sr">"Bulletins publiés de l'élève"</caption>
            <thead>
                <tr>
                    <th scope="col">"Période"</th>
                    <th scope="col">"Version"</th>
                    <th scope="col">"Publié le"</th>
                </tr>
            </thead>
            <tbody>
                {e.iter().map(|b| view! {
                    <tr>
                        <th scope="row">{b.periode_libelle.clone()}</th>
                        <td>{b.version}</td>
                        <td>{b.publie_le.map(date_heure_paris).unwrap_or_default()}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
        {move || match guichet.get() {
            None => view! {
                <p class="texte-attenue">
                    "Pour délivrer un duplicata, consultez d'abord « Qui peut recevoir un document ? » : le demandeur se choisit parmi les personnes qui peuvent recevoir."
                </p>
            }.into_any(),
            Some(g) => {
                let mut options = vec![("eleve".to_string(), "L'élève lui-même".to_string())];
                options.extend(g.personnes.iter().filter(|p| p.peut_recevoir).map(|p| {
                    (format!("p:{}", p.personne_id), modele::nom_complet(p.prenom.as_deref().unwrap_or(""), &p.nom))
                }));
                let boutons = e.iter().map(|b| {
                    let id = b.bulletin_id;
                    let libelle = format!("Duplicata : {}, version {}", b.periode_libelle, b.version);
                    view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| duplicata(id))>
                            {libelle}
                        </Bouton>
                    }
                }).collect_view();
                let ajouts = e.iter().map(|b| {
                    let id = b.bulletin_id;
                    let libelle = format!("Ajouter les nouveaux destinataires : {}, version {}", b.periode_libelle, b.version);
                    view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                let r = session::client().eva15_ajouter_destinataires(id).await?;
                                Ok(match r.ajoutes {
                                    0 => "Aucun nouveau destinataire.".to_string(),
                                    n => format!("{n} destinataire(s) ajouté(s)."),
                                })
                            });
                        })>
                            {libelle}
                        </Bouton>
                    }
                }).collect_view();
                view! {
                    <Selection id=id_demandeur.clone() libelle="Qui demande le duplicata ?".to_string() valeur=demandeur options=options
                        aide="Le serveur relit le lien et les restrictions à l'instant ; sinon la réponse est un refus neutre.".to_string()/>
                    <div class="evs-ligne">{boutons}</div>
                    <div class="evs-ligne">{ajouts}</div>
                    <RetourEcriture ecriture=ecriture/>
                }.into_any()
            }
        }}
    }
    .into_any()
}
