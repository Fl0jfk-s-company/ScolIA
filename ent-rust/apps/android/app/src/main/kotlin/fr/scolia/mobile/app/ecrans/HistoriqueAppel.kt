package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.HistoriqueAppel
import fr.scolia.mobile.core.IncoherenceLigneAppel
import fr.scolia.mobile.core.LigneHistoriqueAppel
import fr.scolia.mobile.core.historiqueLigneAppel
import fr.scolia.mobile.core.incoherencesAppel

// Lecture seule : historique d'une ligne d'appel et incohérences d'un appel. Le serveur décide qui voit quoi ; un refus se dit en une phrase.

private fun phrase(e: Exception) = when (e) {
    is ErreurApi.Interdit -> "Vous n'avez pas accès à cette information."
    else -> e.message ?: "Lecture impossible."
}

/** « Historique » d'un élève sur la feuille d'appel : chaque changement d'état, qui l'a fait par quel canal, pourquoi. */
@Composable
fun BoutonHistoriqueAppel(modele: AppModele, appelId: String, eleveId: String, nom: String) {
    var ouvert by remember { mutableStateOf(false) }
    var lignes by remember { mutableStateOf<List<LigneHistoriqueAppel>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }

    TextButton(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("historique-appel-$eleveId")) { Text("Historique") }
    if (!ouvert) return
    LaunchedEffect(appelId, eleveId) {
        lignes = null
        erreur = null
        try {
            lignes = HistoriqueAppel.trier(modele.client!!.historiqueLigneAppel(appelId, eleveId))
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = phrase(e)
        }
    }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { ouvert = false },
        title = { Text("Historique : $nom") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MessageErreur(erreur)
                val l = lignes
                if (l == null && erreur == null) Text("Chargement…")
                if (l != null && l.isEmpty()) Text(HistoriqueAppel.AUCUN)
                l?.forEach {
                    Column {
                        Text(HistoriqueAppel.titre(it), style = MaterialTheme.typography.bodyLarge)
                        Text(HistoriqueAppel.detail(it), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { ouvert = false }) { Text("Fermer") } },
    )
}

/** « Incohérences » d'un appel : élèves dont les états se contredisent, avec le noms tels qu'affichés sur la feuille. */
@Composable
fun BoutonIncoherencesAppel(modele: AppModele, appelId: String, noms: Map<String, String>) {
    var ouvert by remember { mutableStateOf(false) }
    var lignes by remember { mutableStateOf<List<IncoherenceLigneAppel>?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }

    OutlinedButton(onClick = { ouvert = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("incoherences-appel")) { Text("Incohérences") }
    if (!ouvert) return
    LaunchedEffect(appelId) {
        lignes = null
        erreur = null
        try {
            lignes = modele.client!!.incoherencesAppel(appelId)
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = phrase(e)
        }
    }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { ouvert = false },
        title = { Text("Incohérences de l'appel") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MessageErreur(erreur)
                val l = lignes
                if (l == null && erreur == null) Text("Chargement…")
                if (l != null && l.isEmpty()) Text(HistoriqueAppel.AUCUNE_INCOHERENCE)
                l?.forEach {
                    Column {
                        Text(noms[it.eleveId] ?: "Élève", style = MaterialTheme.typography.bodyLarge)
                        Text(HistoriqueAppel.libelleIncoherence(it.code), style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = { ouvert = false }) { Text("Fermer") } },
    )
}
