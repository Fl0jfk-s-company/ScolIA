package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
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
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Sollicitation
import fr.scolia.mobile.core.Sollicitations
import fr.scolia.mobile.core.accepterSollicitation
import fr.scolia.mobile.core.accuserSollicitation
import fr.scolia.mobile.core.mesSollicitations
import fr.scolia.mobile.core.refuserSollicitation
import kotlinx.coroutines.launch

/** Remplacements qu'on me propose (ou impose) : accepter, refuser avec un motif codé, accuser réception. */
@Composable
fun SectionSollicitations(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var aRefuser by remember { mutableStateOf<Sollicitation?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }

    fun agir(action: suspend () -> Unit) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                action()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "Action impossible."
            } finally {
                envoi = false
                version++
            }
        }
    }

    MessageErreur(erreur)
    Chargeur("sollicitations-$version", modele::sessionPerdue, { Lecture(client.mesSollicitations(), false, System.currentTimeMillis()) }) { liste, _ ->
        val ouvertes = Sollicitations.aTraiter(liste)
        if (ouvertes.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Titre("Remplacements à traiter")
                ouvertes.forEach { s ->
                    Card(Modifier.fillMaxWidth().testTag("sollicitation")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            s.seance?.let { Text("${dateFr(it.jour)} ${it.heureDebut.take(5)}-${it.heureFin.take(5)} · ${it.classe} · ${it.matiere}") }
                            Text(s.message)
                            if (s.etat == "designee") {
                                Button(enabled = !envoi, onClick = { agir { client.accuserSollicitation(s.id) } }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("J'ai bien reçu") }
                            } else {
                                Button(enabled = !envoi, onClick = { agir { client.accepterSollicitation(s.id) } }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Accepter") }
                                OutlinedButton(enabled = !envoi, onClick = { aRefuser = s }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Refuser") }
                            }
                        }
                    }
                }
            }
        }
    }

    aRefuser?.let { s ->
        AlertDialog(
            onDismissRequest = { aRefuser = null },
            title = { Text("Pourquoi refuser ?") },
            text = {
                Column {
                    Sollicitations.MOTIFS.forEach { (code, libelle) ->
                        TextButton(onClick = { aRefuser = null; agir { client.refuserSollicitation(s.id, code) } }) { Text(libelle) }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { aRefuser = null }) { Text("Annuler") } },
        )
    }
}
