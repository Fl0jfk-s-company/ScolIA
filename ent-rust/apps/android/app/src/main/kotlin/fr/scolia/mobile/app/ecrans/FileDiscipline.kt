package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AlerteVigilance
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FileDiscipline
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneFile
import fr.scolia.mobile.core.Vigilance
import fr.scolia.mobile.core.alertesVigilance
import fr.scolia.mobile.core.cloreAlerte
import fr.scolia.mobile.core.prendreEnChargeAlerte
import fr.scolia.mobile.core.fileDiscipline
import fr.scolia.mobile.core.prendreEnChargeIncident
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « File discipline » (une ligne dans [RegistreEcrans]). */
val ecranFileDiscipline = EcranDeclare(FileDiscipline.MODULE) { m, _, _ -> EcranFileDiscipline(m) }

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Discipline (socle 13, D11) : la file des incidents ouverts de la vie scolaire, gravité immédiate d'abord (ordre du serveur),
 * et la prise en charge après confirmation. Aucun nom d'élève ni texte de faits ici : le détail est sur le web.
 */
@Composable
fun EcranFileDiscipline(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var choisie by remember { mutableStateOf<LigneFile?>(null) }
    var alerte by remember { mutableStateOf<AlerteVigilance?>(null) }
    var aClore by remember { mutableStateOf<AlerteVigilance?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("File discipline")
        info?.let { Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("file-info")) { Text(it, Modifier.padding(16.dp)) } }
        MessageErreur(erreur)
        Chargeur("discipline-file#$version", modele::sessionPerdue, { directe(client.fileDiscipline()) }) { l, recharger ->
            Text(FileDiscipline.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.forEach { i ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) { Ligne(FileDiscipline.titre(i), FileDiscipline.detail(i)) }
                    if (FileDiscipline.prenable(i)) {
                        OutlinedButton(
                            onClick = { erreur = null; info = null; choisie = i },
                            modifier = Modifier.heightIn(min = 48.dp).testTag("file-prendre-${i.id}"),
                        ) { Text("Prendre") }
                    }
                }
                HorizontalDivider()
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
        Chargeur("discipline-vigilance#$version", modele::sessionPerdue, { directe(client.alertesVigilance()) }) { l, _ ->
            if (l.isNotEmpty()) {
                Titre("Vigilance")
                Text(Vigilance.resume(l), style = MaterialTheme.typography.bodyMedium)
                l.forEach { a ->
                    Ligne(Vigilance.titre(a), Vigilance.detail(a))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (Vigilance.prenable(a)) {
                            OutlinedButton(
                                onClick = { erreur = null; info = null; alerte = a },
                                modifier = Modifier.heightIn(min = 48.dp).testTag("vigilance-prendre-${a.id}"),
                            ) { Text("Prendre") }
                        }
                        OutlinedButton(
                            onClick = { erreur = null; info = null; aClore = a },
                            modifier = Modifier.heightIn(min = 48.dp).testTag("vigilance-clore-${a.id}"),
                        ) { Text("Clore") }
                    }
                    HorizontalDivider()
                }
            }
        }
    }

    fun envoyer(message: String, intention: String, geste: suspend (String) -> Unit) {
        envoi = true
        portee.launch {
            erreur = null
            try {
                modele.cles.executer(intention) { k -> geste(k) }
                info = message
                version++
            } catch (x: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (x: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(x.message)
            } catch (x: kotlinx.coroutines.CancellationException) {
                throw x
            } catch (x: ErreurApi.HorsLigne) {
                erreur = "La connexion a échoué : actualisez avant de recommencer."
                version++
            } catch (x: Exception) {
                erreur = x.message
                version++
            } finally {
                envoi = false
                alerte = null
                aClore = null
            }
        }
    }

    alerte?.let { a ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) alerte = null },
            title = { Text("Prendre en charge cette alerte ?") },
            text = { Text("${Vigilance.titre(a)}\n${Vigilance.detail(a)}") },
            confirmButton = {
                TextButton(enabled = !envoi, modifier = Modifier.testTag("vigilance-confirmer"), onClick = {
                    envoyer("Alerte prise en charge.", Vigilance.intentionPrise(a.id)) { k -> client.prendreEnChargeAlerte(a.id, k) }
                }) { Text("Prendre en charge") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { alerte = null }) { Text("Annuler") } },
        )
    }

    aClore?.let { a ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) aClore = null },
            title = { Text("Clore avec quelle suite ?") },
            text = {
                Column {
                    Vigilance.SUITES.forEach { (code, libelle) ->
                        TextButton(enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("vigilance-suite-$code"), onClick = {
                            envoyer("Alerte close.", Vigilance.intentionCloture(a.id)) { k -> client.cloreAlerte(a.id, code, k) }
                        }) { Text(libelle) }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(enabled = !envoi, onClick = { aClore = null }) { Text("Annuler") } },
        )
    }

    choisie?.let { i ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) choisie = null },
            title = { Text(FileDiscipline.question(i)) },
            text = { Text("L'incident vous est attribué ; les suites se décident sur le web.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("file-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(FileDiscipline.intention(i.id)) { k -> client.prendreEnChargeIncident(i.id, k) }
                                info = "Incident ${i.numero} pris en charge."
                                version++
                            } catch (x: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (x: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(x.message)
                            } catch (x: kotlinx.coroutines.CancellationException) {
                                throw x
                            } catch (x: ErreurApi.HorsLigne) {
                                erreur = FileDiscipline.MESSAGE_COUPURE
                                version++
                            } catch (x: Exception) {
                                // Déjà pris par un collègue, droit insuffisant : message du serveur, puis file relue.
                                erreur = x.message
                                version++
                            } finally {
                                envoi = false
                                choisie = null
                            }
                        }
                    },
                ) { Text("Prendre en charge") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { choisie = null }) { Text("Annuler") } },
        )
    }
}
