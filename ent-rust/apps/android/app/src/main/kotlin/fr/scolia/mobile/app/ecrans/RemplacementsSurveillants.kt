package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.RemplacementsSurveillants
import fr.scolia.mobile.core.remplacementsSurveillants
import fr.scolia.mobile.core.repondreRemplacement
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Remplacements » (une ligne dans [RegistreEcrans]). */
val ecranRemplacements = EcranDeclare(RemplacementsSurveillants.MODULE) { m, _, _ -> EcranRemplacements(m) }

/** Répondre aux demandes de remplacement de surveillants : disponible ou non, créneau par créneau. */
@Composable
fun EcranRemplacements(modele: AppModele) {
    val client = modele.client!!
    val moi = (modele.etat as? EtatConnexion.Connecte)?.me?.userId ?: return
    var version by remember { mutableIntStateOf(0) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun repondre(demande: String, creneau: String, disponible: Boolean) {
        envoi = true
        erreur = null
        portee.launch {
            try {
                client.repondreRemplacement(demande, creneau, disponible)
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
                version++
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Remplacements")
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.remplacementsSurveillants(), false, System.currentTimeMillis()) }) { l, _ ->
            val demandes = RemplacementsSurveillants.miennes(l)
            if (demandes.isEmpty()) Text("Aucune demande de remplacement pour vous.", modifier = Modifier.testTag("remplacements-vide"))
            demandes.forEach { d ->
                HorizontalDivider()
                Ligne(RemplacementsSurveillants.titre(d), RemplacementsSurveillants.detail(d), RemplacementsSurveillants.etat(d))
                d.creneaux.forEach { c ->
                    Text(RemplacementsSurveillants.horaire(c), style = MaterialTheme.typography.titleSmall)
                    c.retenu?.let { Text("Retenu : $it", style = MaterialTheme.typography.bodySmall) }
                    if (d.etat == "ouverte") {
                        val r = RemplacementsSurveillants.maReponse(c, moi)
                        Text(RemplacementsSurveillants.libelleReponse(r), style = MaterialTheme.typography.bodySmall)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = { repondre(d.id, c.id, true) },
                                enabled = !envoi && r != true,
                                modifier = Modifier.heightIn(min = 48.dp).testTag("remplacement-oui-${c.id}"),
                            ) { Text("Disponible") }
                            OutlinedButton(
                                onClick = { repondre(d.id, c.id, false) },
                                enabled = !envoi && r != false,
                                modifier = Modifier.heightIn(min = 48.dp).testTag("remplacement-non-${c.id}"),
                            ) { Text("Pas disponible") }
                        }
                    }
                }
            }
        }
    }
}
