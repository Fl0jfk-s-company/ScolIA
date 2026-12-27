package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Text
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.accuserAstreinte
import fr.scolia.mobile.core.appelsAstreinte
import kotlinx.coroutines.launch

/** Astreinte (socle 44) : mes alertes en attente et l'accusé de réception. */
@Composable
fun EcranAstreinte(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun accuser(intervention: String) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                client.accuserAstreinte(intervention)
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                envoi = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        MessageErreur(erreur)
        Chargeur(
            version, modele::sessionPerdue,
            {
                val l = client.appelsAstreinte().filter { it.pourMoi && it.accuseLe == null }
                Lecture(l, false, System.currentTimeMillis())
            },
        ) { liste, _ ->
            if (liste.isEmpty()) Text("Aucune alerte en attente.")
            liste.forEach { a ->
                Ligne("Astreinte : ${a.lieu ?: "lieu non précisé"}", "En attente de votre accusé")
                Button(
                    onClick = { accuser(a.interventionId) },
                    enabled = !envoi,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("astreinte-accuser"),
                ) { Text("J'accuse réception") }
            }
        }
    }
}
