package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ActionRdv
import fr.scolia.mobile.core.CampagnesRdv
import fr.scolia.mobile.core.campagnesOuvertes
import fr.scolia.mobile.core.maSoiree
import fr.scolia.mobile.core.creneauxCampagne
import fr.scolia.mobile.core.inscrireAttenteCampagne
import fr.scolia.mobile.core.reserverCreneauCampagne
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MesRendezVous
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.RdvIndividuel
import fr.scolia.mobile.core.SaisieCreneauRdv
import fr.scolia.mobile.core.annulerRdv
import fr.scolia.mobile.core.choisirCreneauRdv
import fr.scolia.mobile.core.demanderRdv
import fr.scolia.mobile.core.empechementRdv
import fr.scolia.mobile.core.hotesRdv
import fr.scolia.mobile.core.marquerRdv
import fr.scolia.mobile.core.mesRendezVous
import fr.scolia.mobile.core.proposerCreneauxRdv
import fr.scolia.mobile.core.refuserRdv
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mes rendez-vous » (une ligne dans [RegistreEcrans]). */
val ecranMesRendezVous = EcranDeclare(MesRendezVous.MODULE) { m, c, _ -> EcranMesRendezVous(m, c.espace.profil == Profil.FAMILLE) }

/** Geste en attente de confirmation. */
private class ConfirmationRdv(val titre: String, val texte: String, val succes: String, val action: suspend () -> Unit)

@Composable
fun EcranMesRendezVous(modele: AppModele, famille: Boolean) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    // Le formulaire de demande n'est vidé qu'après un succès.
    var demandes by remember { mutableIntStateOf(0) }
    var demander by remember { mutableStateOf(false) }
    var campagnes by remember { mutableStateOf(false) }
    var soiree by remember { mutableStateOf(false) }
    // Survit au rechargement qui suit une réservation.
    var campagne by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var aConfirmer by remember { mutableStateOf<ConfirmationRdv?>(null) }
    val portee = rememberCoroutineScope()

    fun agir(c: ConfirmationRdv) {
        envoi = true
        erreur = null
        info = null
        portee.launch {
            try {
                c.action()
                info = c.succes
                version++
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "Pas de réseau : l'action n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch (x: Exception) {
                erreur = x.message
                version++ // refus du serveur (créneau pris, trop tard) : la carte montre l'état réel
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes rendez-vous")
        info?.let { Text(it, Modifier.testTag("rdv-info")) }
        MessageErreur(erreur)
        if (famille) {
            OutlinedButton(onClick = { demander = !demander }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-demander")) {
                Text(if (demander) "Fermer la demande" else "Demander un rendez-vous")
            }
            if (demander) {
                AvecEnfants(modele) { enfant ->
                    key(enfant.id, demandes) {
                        FormulaireDemandeRdv(modele, enfant, envoi) { corps, qui ->
                            aConfirmer = ConfirmationRdv("Demander ce rendez-vous ?", "Avec $qui pour ${enfant.prenom}.", "Demande envoyée.") {
                                modele.cles.executer("rdv-demande:${corps.hashCode()}") { k -> client.demanderRdv(corps, k) }
                                demandes++
                                demander = false
                            }
                        }
                    }
                }
            }
        }
        if (famille) {
            OutlinedButton(onClick = { campagnes = !campagnes }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-campagnes")) {
                Text(if (campagnes) "Fermer les campagnes" else "Réunions et campagnes ouvertes")
            }
            if (campagnes) {
                AvecEnfants(modele) { enfant ->
                    key(enfant.id) {
                        CampagnesOuvertes(modele, enfant, version, envoi, campagne, { campagne = it }) { aConfirmer = it }
                    }
                }
            }
        }
        if (!famille) {
            OutlinedButton(onClick = { soiree = !soiree }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-soiree")) {
                Text(if (soiree) "Fermer ma soirée" else "Ma soirée de rendez-vous")
            }
            if (soiree) {
                Chargeur("rdv-soiree-$version", modele::sessionPerdue, {
                    Lecture(client.maSoiree(), false, System.currentTimeMillis())
                }) { lignes, _ ->
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        if (lignes.isEmpty()) Text("Aucun rendez-vous de campagne à venir.")
                        lignes.forEach { Text(CampagnesRdv.libelleSoiree(it)) }
                    }
                }
            }
        }
        OutlinedButton(onClick = { version++ }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        Chargeur("rdv-$version", modele::sessionPerdue, {
            Lecture(MesRendezVous.trier(client.mesRendezVous()), false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun rendez-vous. Vos rendez-vous et vos demandes apparaîtront ici.")
            liste.forEach { r ->
                key(r.id) { CarteRdv(modele, r, envoi) { aConfirmer = it } }
                HorizontalDivider()
            }
        }
    }

    aConfirmer?.let { c ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { aConfirmer = null },
            title = { Text(c.titre) },
            text = { Text(c.texte) },
            confirmButton = { TextButton(modifier = Modifier.testTag("rdv-confirmer"), onClick = { aConfirmer = null; agir(c) }) { Text("Confirmer") } },
            dismissButton = { TextButton(onClick = { aConfirmer = null }) { Text("Retour") } },
        )
    }
}

@Composable
private fun CarteRdv(modele: AppModele, r: RdvIndividuel, envoi: Boolean, confirmer: (ConfirmationRdv) -> Unit) {
    val client = modele.client!!
    val actions = MesRendezVous.actions(r)
    var motif by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var lignes by remember { mutableStateOf(List(MesRendezVous.CRENEAUX_MAX) { SaisieCreneauRdv() }) }
    val horaire = MesRendezVous.horaire(r)

    fun avecMotif(action: ActionRdv, titre: String, succes: String, bloc: suspend (String, String) -> Unit) {
        erreur = MesRendezVous.erreurMotif(r, action, motif)
        if (erreur != null) return
        val saisi = motif.trim()
        confirmer(ConfirmationRdv(titre, listOf(MesRendezVous.titre(r), horaire).filter { it.isNotEmpty() }.joinToString(", "), succes) {
            modele.cles.executer("rdv-$action:${r.id}:${saisi.hashCode()}") { k -> bloc(saisi, k) }
        })
    }

    @Composable
    fun bouton(libelle: String, tag: String, clic: () -> Unit) {
        OutlinedButton(onClick = clic, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("$tag-${r.id}")) { Text(libelle) }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(MesRendezVous.titre(r), style = MaterialTheme.typography.titleSmall)
        Text(
            listOfNotNull(
                MesRendezVous.libelleStatut(r.statut),
                "Confidentiel".takeIf { r.restreint },
                "Convocation".takeIf { r.obligatoire },
            ).joinToString(" · "),
        )
        Text(MesRendezVous.detail(r), style = MaterialTheme.typography.bodyMedium)
        if (horaire.isNotEmpty()) Text(horaire)
        r.motifDernierFait?.let { Text("Motif : $it") }
        if (r.informeSeulement) Text("Vous êtes informé de ce rendez-vous ; l'autre responsable ou l'élève y participe.")

        if (ActionRdv.CHOISIR in actions) {
            r.propositions.forEach { p ->
                bouton("Choisir : ${MesRendezVous.moment(p.debut)}", "rdv-choisir-${p.id}") {
                    confirmer(ConfirmationRdv("Choisir ce créneau ?", MesRendezVous.moment(p.debut), "Rendez-vous confirmé.") {
                        modele.cles.executer("rdv-choisir:${r.id}:${p.id}") { k -> client.choisirCreneauRdv(r.id, p.id, k) }
                    })
                }
            }
        }
        if (ActionRdv.PROPOSER in actions) {
            Text("Proposez jusqu'à trois créneaux (heures de Paris).")
            lignes.forEachIndexed { i, l ->
                fun majLigne(n: SaisieCreneauRdv) { lignes = lignes.mapIndexed { j, a -> if (j == i) n else a } }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(l.jour, { majLigne(l.copy(jour = it)) }, label = { Text("Jour jj/mm/aaaa") }, singleLine = true, modifier = Modifier.weight(2f).testTag("rdv-jour-$i"))
                    OutlinedTextField(l.debut, { majLigne(l.copy(debut = it)) }, label = { Text("De hh:mm") }, singleLine = true, modifier = Modifier.weight(1f).testTag("rdv-de-$i"))
                    OutlinedTextField(l.fin, { majLigne(l.copy(fin = it)) }, label = { Text("À hh:mm") }, singleLine = true, modifier = Modifier.weight(1f).testTag("rdv-a-$i"))
                }
            }
            Button(
                onClick = {
                    erreur = MesRendezVous.erreurCreneaux(lignes)
                    MesRendezVous.creneaux(lignes)?.let { corps ->
                        confirmer(ConfirmationRdv("Proposer ces créneaux ?", corps.creneaux.joinToString("\n") { MesRendezVous.moment(it.debut) }, "Créneaux proposés.") {
                            modele.cles.executer("rdv-creneaux:${r.id}:${corps.hashCode()}") { k -> client.proposerCreneauxRdv(r.id, corps, k) }
                        })
                    }
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-proposer-${r.id}"),
            ) { Text("Proposer ces créneaux") }
        }
        if (ActionRdv.MARQUER in actions) {
            listOf(Triple("honore", "Marquer comme tenu", "Rendez-vous marqué comme tenu."), Triple("non_venu", "Personne n'est venu", "Absence signalée."))
                .forEach { (issue, libelle, succes) ->
                    bouton(libelle, "rdv-$issue") {
                        confirmer(ConfirmationRdv("$libelle ?", MesRendezVous.titre(r), succes) {
                            modele.cles.executer("rdv-marquer:${r.id}:$issue") { k -> client.marquerRdv(r.id, issue, k) }
                        })
                    }
                }
        }
        if (actions.any { it == ActionRdv.EMPECHEMENT || it == ActionRdv.REFUSER || it == ActionRdv.ANNULER }) {
            OutlinedTextField(motif, { motif = it }, label = { Text("Motif") }, modifier = Modifier.fillMaxWidth().testTag("rdv-motif-${r.id}"))
        }
        MessageErreur(erreur)
        if (ActionRdv.EMPECHEMENT in actions) {
            bouton("Je ne peux plus", "rdv-empechement") {
                avecMotif(ActionRdv.EMPECHEMENT, "Prévenir que vous ne pouvez plus ?", "L'hôte est prévenu.") { m, k -> client.empechementRdv(r.id, m, k) }
            }
        }
        if (ActionRdv.REFUSER in actions) {
            bouton("Refuser", "rdv-refuser") {
                avecMotif(ActionRdv.REFUSER, "Refuser cette demande ?", "Demande refusée.") { m, k -> client.refuserRdv(r.id, m, k) }
            }
        }
        if (ActionRdv.ANNULER in actions) {
            bouton("Annuler le rendez-vous", "rdv-annuler") {
                avecMotif(ActionRdv.ANNULER, "Annuler ce rendez-vous ?", "Rendez-vous annulé.") { m, k -> client.annulerRdv(r.id, m, k) }
            }
        }
    }
}

@Composable
private fun CampagnesOuvertes(
    modele: AppModele,
    enfant: EnfantFamille,
    version: Int,
    envoi: Boolean,
    ouverte: String?,
    ouvrir: (String) -> Unit,
    confirmer: (ConfirmationRdv) -> Unit,
) {
    val client = modele.client!!
    Chargeur("rdv-campagnes-${enfant.id}-$version", modele::sessionPerdue, {
        Lecture(client.campagnesOuvertes(enfant.id), false, System.currentTimeMillis())
    }) { liste, _ ->
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (liste.isEmpty()) Text("Aucune campagne ouverte pour ${enfant.prenom}.")
            liste.forEach { c ->
                Text(c.nom, style = MaterialTheme.typography.titleSmall)
                Text(CampagnesRdv.resume(c))
                if (ouverte != c.id) {
                    OutlinedButton(onClick = { ouvrir(c.id) }, modifier = Modifier.heightIn(min = 48.dp).testTag("rdv-creneaux-${c.id}")) {
                        Text("Voir les créneaux")
                    }
                } else {
                    Chargeur("rdv-creneaux-${c.id}-${enfant.id}-$version", modele::sessionPerdue, {
                        Lecture(CampagnesRdv.parHote(client.creneauxCampagne(c.id, enfant.id)), false, System.currentTimeMillis())
                    }) { hotes, _ ->
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (hotes.isEmpty()) Text("Aucun créneau à venir.")
                            hotes.forEach { h ->
                                Text(h.nom, style = MaterialTheme.typography.titleSmall)
                                if (h.pris) Text("Rendez-vous pris")
                                h.reservables.forEach { s ->
                                    val libelle = CampagnesRdv.libelleCreneau(s)
                                    OutlinedButton(
                                        onClick = {
                                            confirmer(ConfirmationRdv("Réserver ce créneau ?", "${h.nom}, $libelle, pour ${enfant.prenom}.", "Rendez-vous réservé.") {
                                                modele.cles.executer("rdv-reserver:${s.id}:${enfant.id}") { k -> client.reserverCreneauCampagne(s.id, enfant.id, k) }
                                            })
                                        },
                                        enabled = !envoi,
                                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-reserver-${s.id}"),
                                    ) { Text("Réserver : $libelle") }
                                }
                                if (h.attentePossible) {
                                    Text("Complet.")
                                    OutlinedButton(
                                        onClick = {
                                            confirmer(ConfirmationRdv(
                                                "S'inscrire en liste d'attente ?",
                                                "${h.nom}, pour ${enfant.prenom}.",
                                                "Inscrit en liste d'attente : une place libérée vous sera proposée.",
                                            ) {
                                                modele.cles.executer("rdv-attente:${c.id}:${h.hoteUserId}:${enfant.id}") { k ->
                                                    client.inscrireAttenteCampagne(c.id, h.hoteUserId, enfant.id, k)
                                                }
                                            })
                                        },
                                        enabled = !envoi,
                                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-attente-${h.hoteUserId}"),
                                    ) { Text("Liste d'attente") }
                                }
                            }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun PucesRdv(titre: String, choix: List<Pair<String, String>>, choisi: String?, surChoix: (String) -> Unit) {
    Text(titre, style = MaterialTheme.typography.titleSmall)
    androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        choix.forEach { (code, libelle) ->
            FilterChip(selected = code == choisi, onClick = { surChoix(code) }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp))
        }
    }
}

@Composable
private fun FormulaireDemandeRdv(
    modele: AppModele,
    enfant: EnfantFamille,
    envoi: Boolean,
    envoyer: (fr.scolia.mobile.core.DemandeRdv, String) -> Unit,
) {
    val client = modele.client!!
    // La personne choisie ne suit pas un changement d'enfant.
    var hote by remember(enfant.id) { mutableStateOf<Pair<String, String>?>(null) }
    var motif by remember { mutableStateOf("resultats") }
    var detail by remember { mutableStateOf("") }
    var modalite by remember { mutableStateOf("sur_place") }
    var accessibilite by remember { mutableStateOf(false) }
    var interprete by remember { mutableStateOf(false) }
    var tente by remember { mutableStateOf(false) }

    @Composable
    fun case(libelle: String, coche: Boolean, maj: (Boolean) -> Unit) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(coche, maj)
            Text(libelle)
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Personne à rencontrer", style = MaterialTheme.typography.titleSmall)
        Chargeur("rdv-hotes-${enfant.id}", modele::sessionPerdue, {
            Lecture(client.hotesRdv(enfant.id), false, System.currentTimeMillis())
        }) { hotes, _ ->
            if (hotes.isEmpty()) Text("Personne à solliciter pour ${enfant.prenom}.")
            Column {
                hotes.forEach { h ->
                    val libelle = MesRendezVous.libelleHote(h)
                    FilterChip(selected = hote?.first == h.userId, onClick = { hote = h.userId to libelle }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("rdv-hote-${h.userId}"))
                }
            }
        }
        PucesRdv("Sujet", MesRendezVous.MOTIFS.map { it to MesRendezVous.libelleMotif(it) }, motif) { motif = it }
        OutlinedTextField(detail, { detail = it }, label = { Text("Précision (facultatif)") }, modifier = Modifier.fillMaxWidth())
        PucesRdv("Modalité souhaitée", MesRendezVous.MODALITES.map { it to MesRendezVous.libelleModalite(it) }, modalite) { modalite = it }
        case("J'ai besoin d'un lieu accessible", accessibilite) { accessibilite = it }
        case("J'ai besoin d'un interprète", interprete) { interprete = it }
        if (tente && hote == null) MessageErreur("Choisissez la personne à rencontrer.")
        Button(
            onClick = {
                tente = true
                MesRendezVous.demande(enfant.id, hote?.first, motif, detail, modalite, accessibilite, interprete)
                    ?.let { envoyer(it, hote!!.second) }
            },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("rdv-envoyer"),
        ) { Text("Envoyer la demande") }
    }
}
