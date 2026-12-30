package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.EpisodeAQualifier
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Qualifications
import fr.scolia.mobile.core.QualifierBody
import fr.scolia.mobile.core.episodesAQualifier
import fr.scolia.mobile.core.qualifierEpisode
import kotlinx.coroutines.launch

/** Absences à qualifier. Sans le droit, la lecture est refusée et la section ne s'affiche pas. */
@Composable
fun SectionQualification(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var version by remember { mutableIntStateOf(0) }
    var liste by remember { mutableStateOf<List<EpisodeAQualifier>>(emptyList()) }
    var choisie by remember { mutableStateOf<EpisodeAQualifier?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }

    androidx.compose.runtime.LaunchedEffect(version) {
        liste = try {
            client.episodesAQualifier()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            emptyList()
        }
    }

    MessageErreur(erreur)
    if (liste.isNotEmpty()) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Titre("Absences à qualifier")
            liste.forEach { e ->
                Card(Modifier.fillMaxWidth().testTag("qualification-${e.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(e.eleve ?: "Élève")
                        Text(if (e.jourDebut == e.jourFin) dateFr(e.jourDebut) else "${dateFr(e.jourDebut)} au ${dateFr(e.jourFin)}")
                        OutlinedButton(onClick = { erreur = null; choisie = e }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Qualifier") }
                    }
                }
            }
        }
    }

    choisie?.let { e ->
        AlertDialog(
            onDismissRequest = { choisie = null },
            title = { Text("Qualifier l'absence de ${e.eleve ?: "l'élève"}") },
            text = {
                Column {
                    Qualifications.CHOIX.forEach { (code, libelle) ->
                        TextButton(onClick = {
                            choisie = null
                            portee.launch {
                                try {
                                    client.qualifierEpisode(e.id, QualifierBody(code, e.version))
                                } catch (x: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (x: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(x.message)
                                } catch (x: kotlinx.coroutines.CancellationException) {
                                    throw x
                                } catch (x: Exception) {
                                    erreur = x.message ?: "Action impossible."
                                }
                                version++
                            }
                        }) { Text(libelle) }
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { choisie = null }) { Text("Annuler") } },
        )
    }
}
