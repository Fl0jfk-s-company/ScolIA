package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.CreneauInstallation
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InstallationFamille
import fr.scolia.mobile.core.InternatInstallation
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ReservationInstallationSaisie
import fr.scolia.mobile.core.annulerInstallation
import fr.scolia.mobile.core.bilansInternatFamille
import fr.scolia.mobile.core.installationsFamille
import fr.scolia.mobile.core.reserverInstallation
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Internat : installation et bilan » (une ligne dans [RegistreEcrans]). */
val ecranInternatInstallation = EcranDeclare(InternatInstallation.MODULE) { m, _, _ -> EcranInternatInstallation(m) }

// « Internat : installation et bilan » (socle 41, famille) : réserver, déplacer ou annuler le créneau d'installation de
// l'interne, lire le bilan de la semaine publié par l'internat. Le serveur juge tout (lien, fenêtre, places, créneau passé).
// Rien en cache hors ligne ; les vœux de cohabitation restent sur le web.

@Composable
fun EcranInternatInstallation(modele: AppModele) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Installation à l'internat")
        Chargeur("internat-installation", modele::sessionPerdue, {
            Lecture(InternatInstallation.trier(modele.client!!.installationsFamille()), false, System.currentTimeMillis())
        }) { l, recharger ->
            if (l.isEmpty()) Text(InternatInstallation.AUCUNE_INSTALLATION, Modifier.testTag("installation-vide"))
            l.forEach { InstallationEnfant(modele, it, recharger) }
        }
        Titre("Bilan de la semaine")
        AvecEnfants(modele) { enfant -> BilansEnfant(modele, enfant) }
        Text(InternatInstallation.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun InstallationEnfant(modele: AppModele, i: InstallationFamille, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    var choix by remember(i.eleveId) { mutableStateOf<CreneauInstallation?>(null) }
    var annuler by remember(i.eleveId) { mutableStateOf(false) }
    var envoi by remember(i.eleveId) { mutableStateOf(false) }
    var message by remember(i.eleveId) { mutableStateOf<String?>(null) }

    fun agir(succes: String, action: suspend () -> Unit) {
        envoi = true
        portee.launch {
            message = null
            try {
                action()
                message = succes
                recharger()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                message = e.message ?: "L'opération n'a pas abouti."
            } finally {
                envoi = false
                choix = null
                annuler = false
            }
        }
    }

    Titre("${i.prenom} · ${i.creneaux.titre}")
    i.creneaux.lieu?.takeIf { it.isNotBlank() }?.let { Text("Lieu : $it", style = MaterialTheme.typography.bodyMedium) }
    Text(InternatInstallation.etat(i), Modifier.testTag("installation-etat-${i.eleveId}"))
    MessageErreur(message?.takeIf { it != InternatInstallation.RESERVE && it != InternatInstallation.ANNULE })
    message?.takeIf { it == InternatInstallation.RESERVE || it == InternatInstallation.ANNULE }?.let { Text(it) }

    val r = i.reservation
    if (InternatInstallation.active(r)) {
        OutlinedButton(
            enabled = !envoi, onClick = { annuler = true },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("installation-annuler-${i.eleveId}"),
        ) { Text("Annuler la réservation") }
    }
    InternatInstallation.proposables(i).forEach { c ->
        val sien = InternatInstallation.estLeSien(i, c)
        OutlinedButton(
            enabled = !envoi && !sien, onClick = { choix = c },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("installation-creneau-${c.jour}-${c.debut}"),
        ) {
            Text(InternatInstallation.libelleCreneau(c) + if (sien) " (votre créneau)" else " · ${c.restantes} place(s)")
        }
    }
    HorizontalDivider()

    choix?.let { c ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choix = null },
            title = { Text(if (InternatInstallation.active(r)) "Déplacer l'installation ?" else "Réserver ce créneau ?") },
            text = { Text("${i.prenom} : ${InternatInstallation.libelleCreneau(c)}. Le serveur vérifie la fenêtre de réservation et les places.") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("installation-confirmer"), onClick = {
                    val corps = ReservationInstallationSaisie(i.creneaux.campagneId, i.eleveId, c.jour, c.debut)
                    agir(InternatInstallation.RESERVE) {
                        modele.cles.executer(InternatInstallation.intentionReserver(corps), InternatInstallation.familleReserver(i.eleveId)) { k -> modele.client!!.reserverInstallation(corps, k) }
                    }
                }) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Retour") } },
        )
    }
    if (annuler && r != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) annuler = false },
            title = { Text("Annuler la réservation ?") },
            text = { Text("${i.prenom} : ${InternatInstallation.libelleReservation(r)}. ${InternatInstallation.consequenceAnnulation(i)}") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("installation-confirmer-annulation"), onClick = {
                    agir(InternatInstallation.ANNULE) {
                        modele.cles.executer(InternatInstallation.intention("annuler", r.id)) { k -> modele.client!!.annulerInstallation(r.id, k) }
                    }
                }) { Text("Annuler la réservation") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { annuler = false }) { Text("Retour") } },
        )
    }
}

@Composable
private fun BilansEnfant(modele: AppModele, enfant: EnfantFamille) {
    Chargeur("internat-bilans-${enfant.id}", modele::sessionPerdue, {
        Lecture(InternatInstallation.ordonnerBilans(modele.client!!.bilansInternatFamille(enfant.id)), false, System.currentTimeMillis())
    }) { bilans, _ ->
        if (bilans.isEmpty()) Text(InternatInstallation.AUCUN_BILAN, Modifier.testTag("bilan-vide"))
        bilans.take(8).forEach { b ->
            Titre(InternatInstallation.titreBilan(b))
            b.lignes.forEach { Ligne(InternatInstallation.libelleNature(it.nature), it.texte) }
            HorizontalDivider()
        }
    }
}
