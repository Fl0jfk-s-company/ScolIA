package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import fr.scolia.mobile.core.CourrierPersonnel
import fr.scolia.mobile.core.CourrierRecu
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.changerSuiteCourrier
import fr.scolia.mobile.core.courriersEnRetard
import fr.scolia.mobile.core.monCourrier
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Mon courrier » (une ligne dans [RegistreEcrans]). */
val ecranCourrier = EcranDeclare(CourrierPersonnel.MODULE) { m, _, _ -> EcranCourrier(m) }

/**
 * « Mon courrier » (documents, socle 7, lot D12) : les courriers arrivés qui me sont affectés, à marquer « traité » ou
 * « classé » après confirmation ; la direction voit aussi les courriers en retard. Aucune donnée gardée hors ligne.
 */
@Composable
fun EcranCourrier(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var choix by remember { mutableStateOf<Pair<CourrierRecu, CourrierPersonnel.Suite>?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    // Les retards : un 403 veut dire « pas de droit de gestion » ; la section n'apparaît simplement pas.
    var retards by remember(version) { mutableStateOf<List<CourrierRecu>?>(null) }
    LaunchedEffect(version) {
        retards = try { client.courriersEnRetard() } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (e: Exception) { null }
    }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon courrier")
        resultat?.let { Text(it, modifier = Modifier.testTag("courrier-resultat")) }
        Chargeur(version, modele::sessionPerdue, { Lecture(client.monCourrier(), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun courrier à traiter.")
            liste.forEach { c ->
                Ligne(CourrierPersonnel.titre(c), CourrierPersonnel.detail(c), modifier = Modifier.testTag("courrier-${c.id}"))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    CourrierPersonnel.Suite.entries.forEach { s ->
                        TextButton(onClick = { choix = c to s; erreur = null }, modifier = Modifier.heightIn(min = 48.dp).testTag("courrier-${s.code}-${c.id}")) { Text(s.bouton) }
                    }
                }
                HorizontalDivider()
            }
        }
        retards?.let { l ->
            Text("En retard dans l'établissement", style = MaterialTheme.typography.titleMedium)
            if (l.isEmpty()) Text("Aucun courrier en retard.")
            l.forEach { c ->
                Ligne(CourrierPersonnel.titre(c), CourrierPersonnel.detail(c), modifier = Modifier.testTag("retard-${c.id}"))
                HorizontalDivider()
            }
        }
    }

    val en = choix
    if (en != null) {
        val (c, s) = en
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choix = null },
            title = { Text(s.bouton) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(CourrierPersonnel.confirmation(c, s))
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.heightIn(min = 48.dp).testTag("courrier-confirmer"),
                    onClick = {
                        envoi = true
                        erreur = null
                        portee.launch {
                            try {
                                val r = modele.cles.executer(CourrierPersonnel.intention(c.id, s)) { k -> client.changerSuiteCourrier(c.id, s, k) }
                                resultat = CourrierPersonnel.resultat(r)
                                choix = null
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = CourrierPersonnel.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message ?: "Le changement n'a pas pu être enregistré."
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choix = null }) { Text("Annuler") } },
        )
    }
}
