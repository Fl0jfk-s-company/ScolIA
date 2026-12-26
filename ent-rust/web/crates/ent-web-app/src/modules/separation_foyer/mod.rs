//! **Séparer un foyer** (`/web/eleves/{id}/famille/separation`, socle 4, ADM-21) : qui va où, adresses, e-mails des
//! parents, résidence des enfants, payeurs, date d'effet, aperçu complet puis confirmation. Le serveur décide de tout.

pub mod modele;

use ent_types::comptes_invitations::EnvoiInvitationsDto;
use ent_types::dossier_separation::{
    SeparationBody, SeparationPreparationDto, SeparationResultatDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use self::modele::{
    corps, Saisie, SaisieAdresse, SaisieEnfant, SaisiePayeur, NOUVEAUX,
};
use crate::modules::situation_familiale::foyers_des_responsables;
use crate::modules::situation_familiale::modele::{options, FONDEMENTS_RESIDENCE};
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Un enfant du foyer : ses champs, son nom, et les payeurs à revoir (champs et libellé).
type EnfantSaisi = (ChampsEnfant, String, Vec<(ChampsPayeur, String)>);

#[component]
pub fn PageSeparationFoyer() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let fiche = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().fiche_dossier(id).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    let choix = RwSignal::new(String::new());
    view! {
        <Title text="Séparer un foyer"/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/>
            }.into_any(),
            Some(Ok(f)) => {
                let eleve = f.eleve_id;
                let foyers = foyers_des_responsables(&f.responsables);
                if foyers.is_empty() {
                    return view! {
                        <EtatVide titre="Aucun foyer" message="Aucun responsable de cet élève n'est rattaché à un foyer."/>
                    }.into_any();
                }
                if choix.get_untracked().is_empty() && foyers.len() == 1 {
                    choix.set(foyers[0].0.clone());
                }
                let mut liste = vec![(String::new(), "Choisir…".to_string())];
                liste.extend(foyers);
                view! {
                    <p><a href=format!("/web/eleves/{eleve}/famille")>"Retour à la situation familiale"</a></p>
                    <EnTetePage titre="Séparer un foyer".to_string() surtitre=format!("{} {}", f.prenom, f.nom.to_uppercase())/>
                    <Selection id="sep-foyer" libelle="Foyer à séparer" valeur=choix options=liste/>
                    <Preparation eleve=eleve choix=choix/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Preparation(eleve: Uuid, choix: RwSignal<String>) -> impl IntoView {
    let lu = LocalResource::new(move || {
        let foyer = Uuid::parse_str(&choix.get()).ok();
        async move {
            match foyer {
                Some(f) => session::client().fam_preparer_separation(f).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        {move || match lu.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du foyer…"/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
            }.into_any(),
            Some(Ok(Some(d))) => view! { <Assistant eleve=eleve d=d/> }.into_any(),
        }}
    }
}

#[derive(Clone, Copy)]
struct ChampsAdresse {
    numero: RwSignal<String>,
    voie: RwSignal<String>,
    complement: RwSignal<String>,
    code_postal: RwSignal<String>,
    commune: RwSignal<String>,
}

impl ChampsAdresse {
    fn nouveau() -> Self {
        let champ = || RwSignal::new(String::new());
        Self {
            numero: champ(),
            voie: champ(),
            complement: champ(),
            code_postal: champ(),
            commune: champ(),
        }
    }

    fn lire(&self) -> SaisieAdresse {
        SaisieAdresse {
            numero: self.numero.get_untracked(),
            voie: self.voie.get_untracked(),
            complement: self.complement.get_untracked(),
            code_postal: self.code_postal.get_untracked(),
            commune: self.commune.get_untracked(),
        }
    }
}

#[component]
fn Adresse(prefixe: String, champs: ChampsAdresse) -> impl IntoView {
    view! {
        <ChampTexte id=format!("{prefixe}-numero") libelle="Numéro" valeur=champs.numero/>
        <ChampTexte id=format!("{prefixe}-voie") libelle="Voie" valeur=champs.voie/>
        <ChampTexte id=format!("{prefixe}-complement") libelle="Complément (facultatif)" valeur=champs.complement/>
        <ChampTexte id=format!("{prefixe}-cp") libelle="Code postal" valeur=champs.code_postal inputmode="numeric"/>
        <ChampTexte id=format!("{prefixe}-commune") libelle="Commune" valeur=champs.commune/>
    }
}

#[derive(Clone, Copy)]
struct ChampsEnfant {
    eleve: Uuid,
    mode: RwSignal<String>,
    foyer: RwSignal<String>,
    autre_foyer: RwSignal<String>,
    rythme: RwSignal<String>,
    reference: RwSignal<String>,
    bascule: RwSignal<String>,
    semaine: RwSignal<String>,
    cycle: RwSignal<String>,
    jours: RwSignal<String>,
    fondement: RwSignal<String>,
}

#[derive(Clone)]
struct ChampsPayeur {
    lien: Uuid,
    part: RwSignal<String>,
    seul: RwSignal<bool>,
    part_initiale: String,
    seul_initial: bool,
}

fn foyers_possibles() -> Vec<(String, String)> {
    std::iter::once(("0".to_string(), "Foyer actuel".to_string()))
        .chain((1..=NOUVEAUX).map(|n| (n.to_string(), format!("Nouveau foyer {n}"))))
        .collect()
}

#[component]
fn Assistant(eleve: Uuid, d: SeparationPreparationDto) -> impl IntoView {
    let foyer = d.foyer_id;
    let peut_payeurs = d.peut_definir_payeurs;
    let date_effet = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let restants = ChampsAdresse::nouveau();
    let nouveaux: [ChampsAdresse; NOUVEAUX] = [
        ChampsAdresse::nouveau(),
        ChampsAdresse::nouveau(),
        ChampsAdresse::nouveau(),
    ];
    // (personne, numéro de foyer, e-mail saisi)
    let membres: Vec<(Uuid, RwSignal<String>, RwSignal<String>)> = d
        .membres
        .iter()
        .map(|m| {
            (
                m.personne_id,
                RwSignal::new("0".to_string()),
                RwSignal::new(String::new()),
            )
        })
        .collect();
    let choix_membres: StoredValue<Vec<RwSignal<String>>> =
        StoredValue::new(membres.iter().map(|m| m.1).collect());
    let enfants: Vec<EnfantSaisi> = d
        .enfants
        .iter()
        .map(|e| {
            let champ = |v: &str| RwSignal::new(v.to_string());
            let c = ChampsEnfant {
                eleve: e.eleve_id,
                mode: champ(""),
                foyer: champ("0"),
                autre_foyer: champ("1"),
                rythme: champ("semaines"),
                reference: champ(""),
                bascule: champ("lundi"),
                semaine: champ("1"),
                cycle: champ("14"),
                jours: champ(""),
                fondement: champ(""),
            };
            let payeurs = e
                .liens
                .iter()
                .filter(|l| l.peut_payer || l.payeur)
                .map(|l| {
                    let part = if l.payeur {
                        l.part.map(|p| p.to_string()).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    (
                        ChampsPayeur {
                            lien: l.lien_id,
                            part: RwSignal::new(part.clone()),
                            seul: RwSignal::new(l.paie_seul),
                            part_initiale: part,
                            seul_initial: l.paie_seul,
                        },
                        l.nom.clone(),
                    )
                })
                .collect();
            (c, e.nom.clone(), payeurs)
        })
        .collect();

    let saisie = StoredValue::new((
        membres.clone(),
        enfants
            .iter()
            .map(|(c, nom, p)| {
                (
                    *c,
                    nom.clone(),
                    p.iter().map(|(x, _)| x.clone()).collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
    ));
    let lire = move || -> Saisie {
        saisie.with_value(|(membres, enfants)| Saisie {
            date_effet: date_effet.get_untracked(),
            restants: restants.lire(),
            nouveaux: [nouveaux[0].lire(), nouveaux[1].lire(), nouveaux[2].lire()],
            membres: membres
                .iter()
                .map(|m| (m.0, m.1.get_untracked()))
                .collect(),
            courriels: membres
                .iter()
                .map(|m| (m.0, m.2.get_untracked()))
                .collect(),
            enfants: enfants
                .iter()
                .map(|(c, nom, _)| SaisieEnfant {
                    eleve: c.eleve,
                    nom: nom.clone(),
                    mode: c.mode.get_untracked(),
                    foyer: c.foyer.get_untracked(),
                    autre_foyer: c.autre_foyer.get_untracked(),
                    rythme: c.rythme.get_untracked(),
                    reference: c.reference.get_untracked(),
                    bascule: c.bascule.get_untracked(),
                    semaine: c.semaine.get_untracked(),
                    cycle: c.cycle.get_untracked(),
                    jours: c.jours.get_untracked(),
                    fondement: c.fondement.get_untracked(),
                })
                .collect(),
            payeurs: if peut_payeurs {
                enfants
                    .iter()
                    .map(|(c, _, liens)| {
                        (
                            c.eleve,
                            liens
                                .iter()
                                .map(|l| SaisiePayeur {
                                    lien: l.lien,
                                    part: l.part.get_untracked(),
                                    seul: l.seul.get_untracked(),
                                    part_initiale: l.part_initiale.clone(),
                                    seul_initial: l.seul_initial,
                                })
                                .collect(),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            },
        })
    };

    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    // Aperçu et corps exact qui l'a produit : la confirmation envoie ce qui a été montré.
    let apercu = RwSignal::new(None::<(SeparationBody, SeparationResultatDto)>);
    let fait = RwSignal::new(None::<SeparationResultatDto>);
    let envoyer = move |body: SeparationBody| {
        if en_cours.get_untracked() {
            return;
        }
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client().fam_separer_foyer(foyer, &body).await {
                Ok(r) if r.apercu => apercu.set(Some((body, r))),
                Ok(r) => {
                    apercu.set(None);
                    fait.set(Some(r));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    let voir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match corps(&lire()) {
            Ok(body) => envoyer(body),
            Err(m) => erreur.set(Some(m)),
        }
    };
    let confirmer = Callback::new(move |_: ()| {
        if let Some((mut body, _)) = apercu.get_untracked() {
            body.apercu = false;
            envoyer(body);
        }
    });

    let lignes_membres = d
        .membres
        .iter()
        .zip(membres.iter())
        .enumerate()
        .map(|(i, (m, (_, va, courriel)))| {
            let aide = if !m.a_un_courriel {
                "Aucun e-mail : obligatoire."
            } else if m.courriel_partage {
                "E-mail partagé avec une autre fiche : saisir le sien."
            } else {
                "A déjà un e-mail à lui ; laisser vide pour le garder."
            };
            view! {
                <fieldset class="pile">
                    <legend>{m.nom.clone()}</legend>
                    <Selection id=format!("sep-va-{i}") libelle="Va dans" valeur=*va options=foyers_possibles()/>
                    {m.parent.then(|| view! {
                        <ChampTexte id=format!("sep-courriel-{i}") libelle="E-mail personnel" genre="email"
                            valeur=*courriel aide=aide.to_string()/>
                    })}
                    {m.adresse_protegee.then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Adresse protégée : aucune adresse n'est saisie pour le foyer de cette personne."/>
                    })}
                </fieldset>
            }
        })
        .collect_view();

    let adresses_neuves = (1..=NOUVEAUX)
        .map(|n| {
            let champs = nouveaux[n - 1];
            let numero = n.to_string();
            view! {
                <Show when={
                    let numero = numero.clone();
                    move || choix_membres.with_value(|v| v.iter().any(|s| s.get() == numero))
                }>
                    <fieldset class="pile">
                        <legend>{format!("Adresse du nouveau foyer {n}")}</legend>
                        <Adresse prefixe=format!("sep-neuf-{n}") champs=champs/>
                    </fieldset>
                </Show>
            }
        })
        .collect_view();

    let blocs_enfants = enfants
        .into_iter()
        .enumerate()
        .map(|(i, (c, nom, payeurs))| {
            let payeurs = StoredValue::new(payeurs);
            view! {
                <fieldset class="pile">
                    <legend>{nom}</legend>
                    <Selection id=format!("sep-mode-{i}") libelle="Résidence" valeur=c.mode options=vec![
                        (String::new(), "Choisir…".to_string()),
                        ("principale".to_string(), "Principale".to_string()),
                        ("alternee".to_string(), "Alternée".to_string()),
                        ("inchangee".to_string(), "Inchangée".to_string()),
                    ]/>
                    <Show when=move || c.mode.get() == "principale" || c.mode.get() == "alternee">
                        <Selection id=format!("sep-chez-{i}") libelle="Chez" valeur=c.foyer options=foyers_possibles()/>
                        <Selection id=format!("sep-fondement-{i}") libelle="Fondement" valeur=c.fondement
                            options=options("Choisir…", &FONDEMENTS_RESIDENCE)/>
                    </Show>
                    <Show when=move || c.mode.get() == "alternee">
                        <Selection id=format!("sep-autre-{i}") libelle="En alternance avec" valeur=c.autre_foyer options=foyers_possibles()/>
                        <Selection id=format!("sep-rythme-{i}") libelle="Rythme" valeur=c.rythme options=vec![
                            ("semaines".to_string(), "Une semaine sur deux".to_string()),
                            ("jours".to_string(), "Par jours".to_string()),
                            ("libre".to_string(), "Libre".to_string()),
                        ]/>
                        <Show when=move || c.rythme.get() != "libre">
                            <ChampTexte id=format!("sep-ref-{i}") libelle="Date de référence (début du cycle)" valeur=c.reference genre="date"/>
                        </Show>
                        <Show when=move || c.rythme.get() == "semaines">
                            <Selection id=format!("sep-semaine-{i}") libelle="Semaine du premier foyer" valeur=c.semaine options=vec![
                                ("1".to_string(), "Celle de la date de référence".to_string()),
                                ("2".to_string(), "La suivante".to_string()),
                            ]/>
                            <Selection id=format!("sep-bascule-{i}") libelle="Changement de foyer" valeur=c.bascule options=vec![
                                ("lundi".to_string(), "Le lundi".to_string()),
                                ("vendredi_soir".to_string(), "Le vendredi soir".to_string()),
                            ]/>
                        </Show>
                        <Show when=move || c.rythme.get() == "jours">
                            <ChampTexte id=format!("sep-cycle-{i}") libelle="Longueur du cycle" valeur=c.cycle inputmode="numeric"/>
                            <ChampTexte id=format!("sep-jours-{i}") libelle="Jours du premier foyer (ex. 1,2,8)" valeur=c.jours/>
                        </Show>
                    </Show>
                    {peut_payeurs.then(|| view! {
                        <p>"Payeurs (parts en %, total 100 ; vide : ne paie pas)"</p>
                        {payeurs.get_value().into_iter().enumerate().map(|(j, (p, nom))| view! {
                            <ChampTexte id=format!("sep-part-{i}-{j}") libelle=format!("Part de {nom}") valeur=p.part inputmode="numeric"/>
                            <Case id=format!("sep-seul-{i}-{j}") libelle=format!("{nom} paie seul (compte à part)") coche=p.seul/>
                        }).collect_view()}
                    })}
                </fieldset>
            }
        })
        .collect_view();

    view! {
        <div hidden=move || fait.get().is_some()>
            <form class="pile" on:submit=voir on:input=move |_| apercu.set(None) novalidate>
                <h2>"Qui va où"</h2>
                {lignes_membres}
                <h2>"Adresses"</h2>
                <fieldset class="pile">
                    <legend>"Ceux qui restent : nouvelle adresse (laisser vide si elle ne change pas)"</legend>
                    <Adresse prefixe="sep-restants".to_string() champs=restants/>
                </fieldset>
                {adresses_neuves}
                <h2>"Enfants"</h2>
                {blocs_enfants}
                <ChampTexte id="sep-effet" libelle="Date d'effet (aujourd'hui ou avant)" valeur=date_effet genre="date"/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=Signal::derive(move || en_cours.get())>"Voir l'aperçu"</Bouton>
            </form>
            {move || apercu.get().map(|(_, r)| view! {
                <section class="classe-section" aria-labelledby="sep-apercu">
                    <h2 id="sep-apercu">"Aperçu (rien n'est encore enregistré)"</h2>
                    <Resume r=r/>
                    <Bouton variante=Variante::Danger en_cours=Signal::derive(move || en_cours.get()) on_click=confirmer>
                        "Confirmer la séparation"
                    </Bouton>
                </section>
            })}
        </div>
        {move || fait.get().map(|r| view! { <Termine eleve=eleve r=r/> })}
    }
}

#[component]
fn Resume(r: SeparationResultatDto) -> impl IntoView {
    let nom_foyer = |n: u8| {
        if n == 0 {
            "le foyer actuel".to_string()
        } else {
            format!("le nouveau foyer {n}")
        }
    };
    let foyers = r
        .foyers
        .iter()
        .enumerate()
        .map(|(n, f)| {
            let titre = if f.origine {
                "Foyer actuel (garde ses factures)".to_string()
            } else {
                format!("Nouveau foyer {n}")
            };
            let adresse = if f.adresse_changee {
                "nouvelle adresse"
            } else if f.origine {
                "adresse inchangée"
            } else {
                "sans adresse"
            };
            format!("{titre} : {} ({adresse})", f.personnes.join(", "))
        })
        .collect::<Vec<_>>();
    let enfants = r
        .enfants
        .iter()
        .map(|e| {
            let residence = match e.mode.as_str() {
                "principale" => format!("résidence chez {}", nom_foyer(e.foyer)),
                "alternee" => format!(
                    "résidence alternée entre {} et {}",
                    nom_foyer(e.foyer),
                    nom_foyer(e.autre_foyer.unwrap_or(0))
                ),
                _ => "résidence inchangée".to_string(),
            };
            let payeurs = e
                .payeurs
                .iter()
                .map(|p| {
                    let seul = if p.paie_seul { ", compte à part" } else { "" };
                    format!("{} {} %{seul}", p.nom, p.part)
                })
                .collect::<Vec<_>>()
                .join(" ; ");
            format!("{} : {residence} ; payeurs : {payeurs}", e.nom)
        })
        .collect::<Vec<_>>();
    view! {
        <p>{format!("Date d'effet : {}. Les factures déjà émises ne changent pas.", r.date_effet.format("%d/%m/%Y"))}</p>
        <ul>{foyers.into_iter().chain(enfants).map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
        {r.avertissements.into_iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> }).collect_view()}
    }
}

#[component]
fn Termine(eleve: Uuid, r: SeparationResultatDto) -> impl IntoView {
    let a_inviter = StoredValue::new(r.a_inviter.clone());
    let nombre = r.a_inviter.len();
    let message = RwSignal::new(None::<(Niveau, String)>);
    let en_cours = RwSignal::new(false);
    let inviter = Callback::new(move |_: ()| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        spawn_local(async move {
            let demande = EnvoiInvitationsDto {
                comptes: Vec::new(),
                eleves: Vec::new(),
                responsables: a_inviter.get_value(),
            };
            match session::client().envoyer_invitations(&demande).await {
                Ok(v) => {
                    let envoyees = v.iter().filter(|x| x.resultat == "envoyee").count();
                    message.set(Some((
                        Niveau::Info,
                        format!("{envoyees} invitation(s) envoyée(s) sur {}. Les autres se reprennent depuis les comptes en attente.", v.len()),
                    )));
                }
                Err(e) => message.set(Some((Niveau::Erreur, message_echec(e)))),
            }
            en_cours.set(false);
        });
    });
    view! {
        <Alerte niveau=Niveau::Succes titre="Foyer séparé."/>
        <Resume r=r/>
        {(nombre > 0).then(|| view! {
            <p>{format!("{nombre} parent(s) sans compte.")}</p>
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || en_cours.get()) on_click=inviter>
                "Envoyer les invitations de compte"
            </Bouton>
        })}
        {move || message.get().map(|(n, m)| view! { <Alerte niveau=n titre=m/> })}
        <p><a href=format!("/web/eleves/{eleve}/famille")>"Retour à la situation familiale"</a></p>
    }
}
