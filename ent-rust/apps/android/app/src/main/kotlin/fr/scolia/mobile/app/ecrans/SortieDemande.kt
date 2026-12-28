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
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import fr.scolia.mobile.core.EnfantFamille
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.SortieDemande
import fr.scolia.mobile.core.demanderSortie
import fr.scolia.mobile.core.demandesSortie
import kotlinx.coroutines.launch

val ecranSortieDemande = EcranDeclare(SortieDemande.MODULE) { m, _, _ -> EcranSortieDemande(m) }

private fun <T> lue(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Famille : demander une sortie exceptionnelle et suivre la réponse (socle 14, AS3). */
@Composable
fun EcranSortieDemande(modele: AppModele) {
    val client = modele.client!!
    var enfant by remember { mutableStateOf<EnfantFamille?>(null) }
    var jour by remember { mutableStateOf("") }
    var creneau by remember { mutableStateOf("midi") }
    var motif by remember { mutableStateOf("") }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableStateOf(0) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Sortie exceptionnelle")
        MessageErreur(erreur)
        Chargeur("sortie-enfants", modele::sessionPerdue, { lue(client.mesEnfants().filter { it.peutAutoriserSorties }) }) { l, _ ->
            if (l.isEmpty()) Text("Aucun enfant pour qui vous pouvez autoriser une sortie.")
            l.forEach { e ->
                OutlinedButton(onClick = { enfant = e }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text((if (enfant?.id == e.id) "✓ " else "") + e.nomComplet)
                }
            }
        }
        val choisi = enfant ?: return@Column
        OutlinedTextField(jour, { jour = it }, label = { Text("Jour (AAAA-MM-JJ)") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("sortie-jour"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SortieDemande.CRENEAUX.forEach { c ->
                OutlinedButton(onClick = { creneau = c }, modifier = Modifier.heightIn(min = 48.dp)) { Text((if (creneau == c) "✓ " else "") + SortieDemande.libelleCreneau(c)) }
            }
        }
        OutlinedTextField(motif, { motif = it }, label = { Text("Motif") }, modifier = Modifier.fillMaxWidth().testTag("sortie-motif"))
        val corps = SortieDemande.corps(jour, creneau, motif)
        Button(
            enabled = corps != null && !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sortie-envoyer"),
            onClick = {
                val b = corps ?: return@Button
                envoi = true
                portee.launch {
                    erreur = null
                    try {
                        modele.cles.executer(SortieDemande.intention(choisi.id, b)) { k -> client.demanderSortie(choisi.id, b, k) }
                        motif = ""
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
            },
        ) { Text("Envoyer la demande") }
        Chargeur("sortie-demandes|${choisi.id}|$version", modele::sessionPerdue, { lue(client.demandesSortie(choisi.id)) }) { l, _ ->
            if (l.isEmpty()) Text("Aucune demande pour le moment.")
            l.forEach { d ->
                Ligne("${d.jour} · ${SortieDemande.libelleCreneau(d.creneau)} · ${SortieDemande.libelleStatut(d.statut)}", listOf(d.motif, d.decisionNote).filter { it.isNotBlank() }.joinToString(" — "))
                HorizontalDivider()
            }
        }
    }
}
