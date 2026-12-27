package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.ReserverMonRepas
import fr.scolia.mobile.core.Restauration
import fr.scolia.mobile.core.SelfRestauration
import fr.scolia.mobile.core.annulerMonRepas
import fr.scolia.mobile.core.monRepas
import fr.scolia.mobile.core.reserverMonRepas
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Mon repas au self » (une ligne dans [RegistreEcrans]). */
val ecranMonRepas = EcranDeclare(SelfRestauration.MODULE_MON_REPAS) { m, _, _ -> EcranMonRepas(m) }

// « Mon repas au self » du personnel (socle 40, R7) : réserver ou annuler avant l'heure limite jugée par le serveur.

@Composable
fun EcranMonRepas(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var lundi by remember { mutableStateOf(Restauration.lundi(LocalDate.now(ZoneId.of("Europe/Paris")))) }
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }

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
                erreur = e.message ?: "L'opération n'a pas abouti."
            } finally {
                envoi = false
                version++
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon repas au self")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { lundi = lundi.minusWeeks(1) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Semaine précédente") }
            OutlinedButton(onClick = { lundi = lundi.plusWeeks(1) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Semaine suivante") }
        }
        MessageErreur(erreur)
        Chargeur("mon-repas-$lundi-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.monRepas(lundi.toString(), lundi.plusDays(6).toString()), false, System.currentTimeMillis())
        }) { repas, _ ->
            if (repas.isEmpty()) Text("L'établissement n'ouvre pas la réservation au personnel, ou aucun service cette semaine.")
            repas.forEach { r ->
                Text("${Restauration.libelleJour(LocalDate.parse(r.jour.take(10)))} · ${r.service}")
                if (r.servi) Text("Pris") else if (r.reservationId != null) Text("Réservé")
                if (r.peutReserver) {
                    Button(
                        enabled = !envoi,
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mon-repas-reserver-${r.jour}"),
                        onClick = {
                            agir {
                                modele.cles.executer("mon-repas:${r.activiteId}:${r.jour}") { k ->
                                    modele.client!!.reserverMonRepas(ReserverMonRepas(r.activiteId, r.jour), k)
                                }
                            }
                        },
                    ) { Text("Réserver") }
                }
                val id = r.reservationId
                if (id != null && r.peutAnnuler) {
                    OutlinedButton(
                        enabled = !envoi,
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mon-repas-annuler-$id"),
                        onClick = { agir { modele.cles.executer("mon-repas-annule:$id") { k -> modele.client!!.annulerMonRepas(id, k) } } },
                    ) { Text("Annuler") }
                }
                HorizontalDivider()
            }
        }
    }
}
