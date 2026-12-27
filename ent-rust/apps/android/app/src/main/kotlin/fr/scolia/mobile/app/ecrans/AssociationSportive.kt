package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AssociationSportive
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.monAssociationSportive
import fr.scolia.mobile.core.repondreConvocationSportive
import kotlinx.coroutines.launch

val ecranAssociationSportive = EcranDeclare(AssociationSportive.MODULE) { m, _, _ -> EcranAssociationSportive(m) }

/** Convocations de l'association sportive (socle 43, PS4) : lecture et réponse ; le reste est sur le web. */
@Composable
fun EcranAssociationSportive(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun repondre(id: String, reponse: String) {
        portee.launch {
            erreur = null
            try {
                modele.cles.executer("as-reponse:$id:$reponse") { k -> client.repondreConvocationSportive(id, reponse, k) }
                info = "Réponse enregistrée."
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Association sportive")
        info?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
        MessageErreur(erreur)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.monAssociationSportive(), false, System.currentTimeMillis()) }) { mes, _ ->
            if (mes.eleves.all { it.convocations.isEmpty() }) Text("Aucune convocation. L'adhésion se fait sur le web.")
            mes.eleves.forEach { e ->
                e.convocations.forEach { c ->
                    Card(Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(c.libelle, style = MaterialTheme.typography.titleMedium)
                            Text(e.eleveLibelle.ifBlank { "Élève" })
                            Text("${dateFr(c.jour)} · ${AssociationSportive.rendezVous(c)}")
                            Text(AssociationSportive.libelleReponse(c), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            c.resultat?.let { Text("Résultat de l'équipe : $it") }
                            c.performance?.let { Text("Résultat individuel : $it") }
                            if (c.repondable) {
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(modifier = Modifier.heightIn(min = 48.dp), onClick = { repondre(c.id, "confirme") }) { Text("Présent") }
                                    TextButton(modifier = Modifier.heightIn(min = 48.dp), onClick = { repondre(c.id, "indisponible") }) { Text("Indisponible") }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
