//! **Cohabitation de l'an 1 : bulletins du logiciel tiers** (socle 21, lot V14 ; `21_EVALUATIONS.md`, EVA-233 à
//! EVA-237, CE-89).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Dépôt des bulletins PDF, rapprochement, contrôle, distribution aux familles, bandeau « où sont les notes » | `/web/evaluations/bulletins-tiers` | secrétariat et direction (`livrets.exporter`) ; bandeau : direction |
//!
//! Règles d'écran : **un bulletin non rapproché n'est jamais distribué** (le serveur le garantit, l'écran le dit) ; on
//! contrôle avant de distribuer (rien n'est écrit) ; les destinataires sont relus et figés par le serveur ; les indices
//! lus dans un fichier ne sont montrés qu'au personnel ; le dépôt en série s'arrête sur session perdue, droit refusé ou
//! limite de débit et dit ce qui n'est pas parti ; aucune page n'est bloquée côté client sur l'absence d'un droit.

pub mod fichiers;
pub mod modele;

use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v14::{BulletinTiersDto, LotTiersDto, RapportDistributionDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_heure_paris};
use modele::{
    arret_sur_erreur, bilan_depot, corps_cohabitation, corps_lot, designation, distribuable,
    libelle_logiciel, libelle_statut, motif, options_logiciels, peut_ecarter, peut_rapprocher,
    peut_retirer, phrase_bulletin, phrase_lot, phrase_rapport, taille_texte,
};

fn periode_par_defaut(periodes: &[PeriodeNotesDto]) -> String {
    let jour = aujourdhui();
    periodes
        .iter()
        .find(|p| p.date_debut <= jour && jour <= p.date_fin)
        .or_else(|| periodes.last())
        .map(|p| p.id.to_string())
        .unwrap_or_default()
}

#[component]
pub fn PageBulletinsTiers() -> impl IntoView {
    let periodes = LocalResource::new(|| async { session::client().periodes_notes_annee().await });
    view! {
        <Title text="Bulletins du logiciel tiers"/>
        <EnTetePage
            surtitre="Évaluations".to_string()
            titre="Bulletins du logiciel tiers".to_string()
            sous_titre="L'an 1, les notes restent dans le logiciel tiers : déposer ses bulletins PDF, les rapprocher des élèves, puis les distribuer aux familles.".to_string()
        />
        <BandeauCohabitation/>
        {move || match periodes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des périodes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| periodes.refetch())/>
            }.into_any(),
            Some(Ok(p)) if p.is_empty() => view! {
                <EtatVide titre="Aucune période" message="Les périodes de notes ne sont pas encore définies."/>
            }.into_any(),
            Some(Ok(p)) => view! { <ChoixPeriode periodes=p/> }.into_any(),
        }}
    }
}

// ═══════════════════════════════════ Bandeau « où sont les notes » ═══════════════════════════════════

#[component]
fn BandeauCohabitation() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let actuel = LocalResource::new(move || {
        version.track();
        async { session::client().eva14_cohabitation().await }
    });
    let moteur = use_droits_moteur();
    let actif = RwSignal::new(true);
    let logiciel = RwSignal::new("Charlemagne".to_string());
    let url = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Pré-remplit le formulaire avec le réglage lu, une fois.
    let rempli = RwSignal::new(false);
    Effect::new(move |_| {
        if rempli.get_untracked() {
            return;
        }
        if let Some(Ok(Some(c))) = actuel.get() {
            actif.set(c.actif);
            logiciel.set(c.logiciel_libelle);
            url.set(c.url.unwrap_or_default());
            message.set(c.message);
            rempli.set(true);
        }
    });
    let enregistrer = move |_| match corps_cohabitation(
        actif.get_untracked(),
        &logiciel.get_untracked(),
        &url.get_untracked(),
        &message.get_untracked(),
    ) {
        Err(m) => erreur.set(Some(m)),
        Ok(corps) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client().eva14_regler_cohabitation(&corps).await?;
                Ok("Bandeau enregistré.".to_string())
            });
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="evc14-bandeau">
            <h2 id="evc14-bandeau">"Où consulter les notes"</h2>
            {move || match actuel.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du bandeau…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| actuel.refetch())/>
                }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Aucun bandeau n'est réglé : les familles ne voient pas d'indication."</p> }.into_any(),
                Some(Ok(Some(c))) => view! {
                    <p>
                        <Badge
                            libelle=if c.actif { "Affiché aux familles" } else { "Masqué" }.to_string()
                            ton=if c.actif { TonEtat::Ok } else { TonEtat::Neutre }
                        />
                        " "{c.message}
                    </p>
                }.into_any(),
            }}
            {move || moteur.get().a("periodes.verrouiller").then(|| view! {
                <Case id="evc14-actif".to_string() libelle="Afficher le bandeau aux familles et aux élèves".to_string() coche=actif/>
                <div class="evc14-ligne">
                    <ChampTexte id="evc14-logiciel".to_string() libelle="Nom du logiciel".to_string() valeur=logiciel requis=true/>
                    <ChampTexte
                        id="evc14-url".to_string()
                        libelle="Lien de connexion (facultatif)".to_string()
                        valeur=url
                        genre="url"
                        aide="Adresse en https:// seulement.".to_string()
                    />
                </div>
                <ZoneTexte
                    id="evc14-message".to_string()
                    libelle="Message aux familles (600 caractères au plus)".to_string()
                    valeur=message
                    requis=true
                    erreur=Signal::derive(move || erreur.get())
                />
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
                    "Enregistrer le bandeau"
                </Bouton>
                <RetourEcriture ecriture=ecriture/>
            })}
        </section>
    }
}

// ═══════════════════════════════════ Dépôts d'une période ═══════════════════════════════════

#[component]
fn ChoixPeriode(periodes: Vec<PeriodeNotesDto>) -> impl IntoView {
    let periode = RwSignal::new(periode_par_defaut(&periodes));
    let options: Vec<(String, String)> = periodes
        .iter()
        .map(|p| (p.id.to_string(), p.libelle.clone()))
        .collect();
    view! {
        <div class="evc14-ligne">
            <Selection id="evc14-periode".to_string() libelle="Période".to_string() valeur=periode options=options/>
        </div>
        {move || match Uuid::parse_str(&periode.get()).ok() {
            Some(p) => view! { <ZoneLots periode=p/> }.into_any(),
            None => view! { <EtatVide titre="Choisissez une période" message="Les dépôts se font pour une période."/> }.into_any(),
        }}
    }
}

#[component]
fn ZoneLots(periode: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let lots = LocalResource::new(move || {
        version.track();
        async move { session::client().eva14_lots(periode).await }
    });
    let choisi = RwSignal::new(None::<Uuid>);
    let logiciel = RwSignal::new("charlemagne".to_string());
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        libelle.set(String::new());
    }));
    let ouvrir =
        move |_| match corps_lot(periode, &logiciel.get_untracked(), &libelle.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let l = session::client().eva14_ouvrir_lot(&corps).await?;
                    choisi.set(Some(l.id));
                    Ok("Dépôt ouvert.".to_string())
                });
            }
        };
    view! {
        <section class="classe-section" aria-labelledby="evc14-lots">
            <h2 id="evc14-lots">"Dépôts de la période"</h2>
            {move || match lots.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des dépôts…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lots.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun dépôt pour cette période."</p> }.into_any(),
                Some(Ok(l)) => view! { <TableLots lots=l choisi=choisi/> }.into_any(),
            }}
            <h3>"Ouvrir un nouveau dépôt"</h3>
            <div class="evc14-ligne">
                <Selection id="evc14-logiciel-lot".to_string() libelle="Logiciel d'origine".to_string() valeur=logiciel options=options_logiciels()/>
                <ChampTexte
                    id="evc14-libelle-lot".to_string()
                    libelle="Intitulé (facultatif)".to_string()
                    valeur=libelle
                    erreur=Signal::derive(move || erreur.get())
                />
            </div>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(ouvrir)>
                "Ouvrir le dépôt"
            </Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
        {move || choisi.get().map(|id| view! { <ZoneLot id=id/> })}
    }
}

#[component]
fn TableLots(lots: Vec<LotTiersDto>, choisi: RwSignal<Option<Uuid>>) -> impl IntoView {
    view! {
        <table class="ui-tableau evc14-tableau">
            <caption class="ui-sr">"Dépôts de bulletins de la période"</caption>
            <thead>
                <tr>
                    <th scope="col">"Dépôt"</th>
                    <th scope="col">"Logiciel"</th>
                    <th scope="col">"Déposé le"</th>
                    <th scope="col">"Avancement"</th>
                    <th scope="col"><span class="ui-sr">"Actions"</span></th>
                </tr>
            </thead>
            <tbody>
                {lots.into_iter().map(|l| {
                    let id = l.id;
                    let phrase = phrase_lot(&l);
                    view! {
                        <tr>
                            <th scope="row">{l.libelle.clone()}</th>
                            <td>{libelle_logiciel(&l.logiciel)}</td>
                            <td>{date_heure_paris(l.depose_le)}</td>
                            <td>{phrase}</td>
                            <td>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>
                                    "Ouvrir"<span class="ui-sr">{format!(" le dépôt {}", l.libelle)}</span>
                                </Bouton>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════════════ Un dépôt ═══════════════════════════════════

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Rapprocher,
    Ecarter,
    Retirer,
}

#[component]
fn ZoneLot(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let detail = LocalResource::new(move || {
        version.track();
        async move { session::client().eva14_lot(id).await }
    });
    let controle = RwSignal::new(None::<RapportDistributionDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
    }));
    let champ = NodeRef::<leptos::html::Input>::new();
    let deposer = move |_| {
        ecriture.lancer(async move {
            let Some(input) = champ.get_untracked() else {
                return Err(ApiError::Invalide(
                    "Le champ de fichiers n'est pas prêt.".into(),
                ));
            };
            let lus = fichiers::lire_fichiers(&input).await;
            if lus.is_empty() {
                return Err(ApiError::Invalide(
                    "Choisissez au moins un fichier PDF.".into(),
                ));
            }
            let mut deposes = 0usize;
            let mut echecs: Vec<(String, String)> = Vec::new();
            let mut interrompu = false;
            for l in lus {
                match l {
                    Err((nom, raison)) => echecs.push((nom, raison)),
                    Ok((nom, octets)) => {
                        match session::client().eva14_deposer(id, &nom, &octets).await {
                            Ok(_) => deposes += 1,
                            Err(e) if arret_sur_erreur(&e) => {
                                if deposes == 0 {
                                    return Err(e);
                                }
                                interrompu = true;
                                break;
                            }
                            Err(e) => echecs.push((nom, e.message_utilisateur())),
                        }
                    }
                }
            }
            controle.set(None);
            Ok(bilan_depot(deposes, &echecs, interrompu))
        });
    };
    let controler = move |_| {
        ecriture.lancer(async move {
            let r = session::client().eva14_controle(id).await?;
            let phrase = phrase_rapport(&r);
            controle.set(Some(r));
            Ok(phrase)
        });
    };
    let distribuer = move |_| {
        ecriture.lancer(async move {
            let r = session::client().eva14_distribuer(id).await?;
            controle.set(None);
            Ok(phrase_rapport(&r))
        });
    };
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du dépôt…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
            }.into_any(),
            Some(Ok(d)) => {
                let titre = d.lot.libelle.clone();
                let phrase = phrase_lot(&d.lot);
                let bulletins = d.bulletins.clone();
                view! {
                    <section class="classe-section" aria-labelledby="evc14-lot">
                        <h2 id="evc14-lot" tabindex="-1">{titre}</h2>
                        <p>{phrase}</p>
                        <p class="texte-attenue">
                            "Un bulletin non rapproché n'est jamais distribué. Le nom du fichier peut porter l'INE de l'élève : \
                             le rapprochement est alors automatique, sinon il se fait à la main après avoir regardé l'aperçu."
                        </p>
                        <div class="evc14-actions">
                            <label for="evc14-fichiers">"Bulletins PDF à déposer (10 Mo au plus chacun)"</label>
                            <input id="evc14-fichiers" type="file" accept="application/pdf" multiple=true node_ref=champ/>
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(deposer)>
                                "Déposer les fichiers"
                            </Bouton>
                        </div>
                        <RetourEcriture ecriture=ecriture/>
                        {if bulletins.is_empty() {
                            view! { <p class="texte-attenue">"Aucun bulletin déposé."</p> }.into_any()
                        } else {
                            view! { <TableBulletins bulletins=bulletins version=version controle=controle/> }.into_any()
                        }}
                        <h3>"Distribution aux familles"</h3>
                        <p class="texte-attenue">
                            "Les destinataires sont relus au moment de la distribution : responsables au lien actif avec le droit « voir les notes », \
                             hors interdiction de communication, et l'élève. Contrôlez d'abord : rien n'est écrit."
                        </p>
                        <div class="evc14-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(controler)>
                                "Contrôler avant distribution"
                            </Bouton>
                            <Bouton
                                variante=Variante::Primaire
                                en_cours=ecriture.en_cours
                                desactive=Signal::derive(move || !distribuable(&controle.get()))
                                on_click=Callback::new(distribuer)
                            >
                                "Distribuer aux familles"
                            </Bouton>
                        </div>
                        {move || controle.get().map(|r| view! { <Alerte niveau=Niveau::Info titre=phrase_rapport(&r)/> })}
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
fn TableBulletins(
    bulletins: Vec<BulletinTiersDto>,
    version: RwSignal<u32>,
    controle: RwSignal<Option<RapportDistributionDto>>,
) -> impl IntoView {
    let cible = RwSignal::new(None::<(BulletinTiersDto, Action)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        cible.set(None);
        // Un rapprochement, un écart ou un retrait change ce qui sera distribué : le contrôle lu avant ne vaut plus.
        controle.set(None);
    }));
    view! {
        <table class="ui-tableau evc14-tableau">
            <caption class="ui-sr">"Bulletins déposés"</caption>
            <thead>
                <tr>
                    <th scope="col">"Bulletin"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Fichier"</th>
                    <th scope="col"><span class="ui-sr">"Actions"</span></th>
                </tr>
            </thead>
            <tbody>
                {bulletins.into_iter().map(|b| {
                    let ton = match b.statut.as_str() {
                        "distribue" => TonEtat::Ok,
                        "a_rapprocher" => TonEtat::Avertissement,
                        "rapproche" => TonEtat::Info,
                        _ => TonEtat::Neutre,
                    };
                    let phrase = phrase_bulletin(&b);
                    let nom = designation(&b);
                    let id = b.id;
                    let (r, e, t) = (peut_rapprocher(&b), peut_ecarter(&b), peut_retirer(&b));
                    let (b1, b2, b3) = (b.clone(), b.clone(), b.clone());
                    let fichier = format!("{} ({})", b.nom_fichier, taille_texte(b.taille));
                    view! {
                        <tr>
                            <th scope="row">{nom}</th>
                            <td><Badge libelle=libelle_statut(&b.statut).to_string() ton=ton/></td>
                            <td>{fichier}</td>
                            <td class="evc14-actions">
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let o = session::client().eva14_apercu(id).await?;
                                            enregistrer_telechargement("bulletin.pdf", "application/pdf", &o)
                                                .map_err(ApiError::Invalide)?;
                                            Ok("Aperçu téléchargé.".to_string())
                                        });
                                    })
                                >
                                    "Aperçu"<span class="ui-sr">{format!(" : {phrase}")}</span>
                                </Bouton>
                                {r.then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cible.set(Some((b1.clone(), Action::Rapprocher))))>
                                        "Rapprocher"
                                    </Bouton>
                                })}
                                {e.then(|| view! {
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cible.set(Some((b2.clone(), Action::Ecarter))))>
                                        "Écarter"
                                    </Bouton>
                                })}
                                {t.then(|| view! {
                                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| cible.set(Some((b3.clone(), Action::Retirer))))>
                                        "Retirer"
                                    </Bouton>
                                })}
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        <RetourEcriture ecriture=ecriture/>
        {move || cible.get().map(|(b, a)| match a {
            Action::Rapprocher => view! { <PanneauRapprocher b=b ecriture=ecriture/> }.into_any(),
            Action::Ecarter => view! { <PanneauMotif b=b retirer=false ecriture=ecriture/> }.into_any(),
            Action::Retirer => view! { <PanneauMotif b=b retirer=true ecriture=ecriture/> }.into_any(),
        })}
    }
}

#[component]
fn PanneauRapprocher(b: BulletinTiersDto, ecriture: Ecriture) -> impl IntoView {
    let id = b.id;
    let nom = designation(&b);
    let choix = Callback::new(move |(eleve, _libelle): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client().eva14_rapprocher(id, eleve).await?;
            Ok("Bulletin rapproché de l'élève.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="evc14-rapprocher">
            <h3 id="evc14-rapprocher">{format!("Rapprocher « {nom} »")}</h3>
            <p class="texte-attenue">
                "Regardez l'aperçu pour vérifier le nom sur le bulletin, puis cherchez l'élève. Le choix est enregistré tout de suite ; \
                 il peut être corrigé tant que le bulletin n'est pas distribué."
            </p>
            <RechercheEleve
                id="evc14-recherche".to_string()
                libelle="Chercher l'élève (2 caractères au moins)".to_string()
                action="Rapprocher avec".to_string()
                on_choisir=choix
            />
        </section>
    }
}

#[component]
fn PanneauMotif(b: BulletinTiersDto, retirer: bool, ecriture: Ecriture) -> impl IntoView {
    let id = b.id;
    let nom = designation(&b);
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |_| match motif(&texte.get_untracked()) {
        Err(m) => erreur.set(Some(m)),
        Ok(m) => {
            erreur.set(None);
            ecriture.lancer(async move {
                if retirer {
                    session::client().eva14_retirer(id, &m).await?;
                    Ok("Bulletin retiré : les familles ne le voient plus.".to_string())
                } else {
                    session::client().eva14_ecarter(id, &m).await?;
                    Ok("Bulletin écarté.".to_string())
                }
            });
        }
    };
    let (titre, bouton) = if retirer {
        (format!("Retirer « {nom} »"), "Retirer le bulletin")
    } else {
        (format!("Écarter « {nom} »"), "Écarter le bulletin")
    };
    view! {
        <section class="classe-section" aria-labelledby="evc14-motif">
            <h3 id="evc14-motif">{titre}</h3>
            <ZoneTexte
                id="evc14-motif-texte".to_string()
                libelle="Motif (3 à 500 caractères)".to_string()
                valeur=texte
                requis=true
                erreur=Signal::derive(move || erreur.get())
            />
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>
                {bouton}
            </Bouton>
        </section>
    }
}
