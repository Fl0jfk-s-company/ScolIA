package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.AvisRecu
import fr.scolia.mobile.core.AvisRecus
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PourquoiAvis
import fr.scolia.mobile.core.accuserAvis
import fr.scolia.mobile.core.mesAvisRecus
import fr.scolia.mobile.core.ouvrirAvis
import fr.scolia.mobile.core.pourquoiAvis
import fr.scolia.mobile.core.toutMarquerLu
import kotlinx.coroutines.launch

// « Ce que j'ai reçu » (socle 8, N8 et N14) : mes avis remis, leur état, les canaux utilisés. Jamais le contenu d'un message : il se lit
// dans l'ENT. Un avis qui demande une preuve (urgence 2 ou 3) se confirme par « J'ai pris connaissance », geste jamais déduit d'une
// ouverture. « Tout marquer lu » ne change que l'affichage. Rien en cache hors ligne.

@Composable
fun SectionAvisRecus(modele: AppModele) {
    var version by remember { mutableStateOf(0) }
    val portee = rememberCoroutineScope()
    var erreur by remember { mutableStateOf<String?>(null) }
    Text("Ce que j'ai reçu", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
    Chargeur("avis-recus-$version", modele::sessionPerdue, {
        Lecture(AvisRecus.trier(modele.client!!.mesAvisRecus()), false, System.currentTimeMillis())
    }) { avis, recharger ->
        MessageErreur(erreur)
        if (avis.isEmpty()) Text("Aucun avis reçu pour le moment.", Modifier.testTag("avis-vide"))
        val aAccuser = AvisRecus.aAccuser(avis)
        if (aAccuser > 0) {
            Text(
                if (aAccuser == 1) "Un avis attend votre confirmation." else "$aAccuser avis attendent votre confirmation.",
                style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag("avis-a-confirmer"),
            )
        }
        avis.take(30).forEach { a -> CarteAvis(modele, a, { erreur = it }, { version++; recharger() }) }
        if (avis.any { it.statut == "remis" && !it.accuseAttendu }) {
            TextButton(
                modifier = Modifier.testTag("avis-tout-lu"),
                onClick = {
                    portee.launch {
                        try {
                            modele.cles.executer(AvisRecus.INTENTION_TOUT_LU) { k -> modele.client!!.toutMarquerLu(null, k) }
                            erreur = null
                            version++
                        } catch (e: Exception) {
                            erreur = messageAvis(modele, e)
                        }
                    }
                },
            ) { Text("Tout marquer comme lu") }
        }
    }
}

private fun messageAvis(modele: AppModele, e: Exception): String? {
    when (e) {
        is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
        is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
        is kotlinx.coroutines.CancellationException -> throw e
        else -> return e.message ?: "L'envoi n'a pas abouti."
    }
    return null
}

@Composable
private fun CarteAvis(modele: AppModele, a: AvisRecu, surErreur: (String?) -> Unit, recharger: () -> Unit) {
    val portee = rememberCoroutineScope()
    var envoi by remember(a.avisId) { mutableStateOf(false) }
    var pourquoi by remember(a.avisId) { mutableStateOf<PourquoiAvis?>(null) }

    fun agir(relire: Boolean = true, bloc: suspend () -> Unit) {
        envoi = true
        portee.launch {
            try {
                bloc()
                surErreur(null)
                if (relire) recharger()
            } catch (e: Exception) {
                surErreur(messageAvis(modele, e))
            } finally {
                envoi = false
            }
        }
    }

    Card(Modifier.fillMaxWidth().testTag("avis-${a.avisId}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(a.libelle, style = MaterialTheme.typography.titleSmall)
            Text(AvisRecus.etat(a), color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text("Reçu : ${AvisRecus.canaux(a)}", style = MaterialTheme.typography.bodySmall)
            if (a.accuseAttendu && !a.annule) {
                Button(
                    enabled = !envoi,
                    onClick = { agir { modele.cles.executer(AvisRecus.intention(a.avisId)) { k -> modele.client!!.accuserAvis(a.avisId, k) } } },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("avis-accuser-${a.avisId}"),
                ) { Text("J'ai pris connaissance") }
            } else if (a.statut == "remis" && !a.annule) {
                OutlinedButton(
                    enabled = !envoi,
                    onClick = { agir { modele.cles.executer("avis-ouvrir:${a.avisId}") { k -> modele.client!!.ouvrirAvis(a.avisId, k) } } },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("avis-lu-${a.avisId}"),
                ) { Text("Marquer comme lu") }
            }
            val p = pourquoi
            if (p == null) {
                TextButton(
                    enabled = !envoi,
                    onClick = { agir(relire = false) { pourquoi = modele.client!!.pourquoiAvis(a.avisId) } },
                    modifier = Modifier.testTag("avis-pourquoi-${a.avisId}"),
                ) { Text("Pourquoi ai-je reçu cela ?") }
            } else {
                Text(AvisRecus.libelleRaison(p.raison), style = MaterialTheme.typography.bodySmall)
                Text("Envois : ${AvisRecus.libellesCanaux(p)}", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}
