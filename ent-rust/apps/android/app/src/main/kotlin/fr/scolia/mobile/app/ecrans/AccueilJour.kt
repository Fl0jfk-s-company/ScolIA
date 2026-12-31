package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AccueilMobile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.accueilJour
import fr.scolia.mobile.core.noterArrivee
import kotlinx.coroutines.launch

/** La liste du jour de l'accueil : qui est attendu, pour qui, et noter son arrivée. */
@Composable
fun EcranAccueilJour(modele: AppModele, retour: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun arrive(id: String) = portee.launch {
        erreur = null
        envoi = true
        try {
            client.noterArrivee(id)
            version++
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message
        } finally {
            envoi = false
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Agenda") }
        Titre("Accueil du jour")
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.accueilJour(), false, System.currentTimeMillis()) }) { j, _ ->
            if (j.elements.isEmpty()) Text("Personne n'est attendu aujourd'hui.")
            j.elements.forEach { a ->
                Ligne(AccueilMobile.titre(a), AccueilMobile.detail(a), AccueilMobile.etat(a), Modifier)
                a.rdvId?.takeIf { AccueilMobile.peutNoter(a) }?.let { id ->
                    OutlinedButton(onClick = { arrive(id) }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("accueil-arrive")) {
                        Text("Est arrivé")
                    }
                }
                HorizontalDivider()
            }
        }
    }
}
