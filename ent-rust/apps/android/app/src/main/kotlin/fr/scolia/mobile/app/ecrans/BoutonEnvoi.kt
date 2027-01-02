package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.core.ErreurApi
import kotlinx.coroutines.launch

/**
 * Bouton d'un envoi unique : une intention, une clé d'idempotence, désactivé pendant l'envoi. Après succès, la phrase
 * [fait] remplace le bouton (pas de second envoi) ; un refus du serveur se lit tel quel sous le bouton.
 */
@Composable
internal fun BoutonEnvoi(modele: AppModele, tag: String, libelle: String, intention: String, fait: String, appel: suspend (String) -> Unit) {
    var envoi by remember(intention) { mutableStateOf(false) }
    var reussi by remember(intention) { mutableStateOf(false) }
    var erreur by remember(intention) { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    if (reussi) {
        Text(fait, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("$tag-fait"), color = MaterialTheme.colorScheme.primary)
        return
    }
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag),
        onClick = {
            envoi = true
            erreur = null
            portee.launch {
                try {
                    modele.cles.executer(intention) { k -> appel(k) }
                    reussi = true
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
                }
            }
        },
    ) { Text(libelle) }
    MessageErreur(erreur)
}
