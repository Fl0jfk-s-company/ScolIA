package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Casquette
import fr.scolia.mobile.core.Casquettes
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.basculerCasquette
import fr.scolia.mobile.core.casquettes
import kotlinx.coroutines.launch

/**
 * « Changer d'espace » dans « Mon compte » (personnels, socle 6, PRS-29) : un professeur qui est aussi parent passe d'un espace à
 * l'autre sans se déconnecter. N'apparaît que si le compte a plusieurs espaces. Le serveur change la casquette de la session ; on
 * relit ensuite l'identité et les droits, et les lectures gardées de l'autre espace sont purgées.
 */
@Composable
fun SectionCasquettes(modele: AppModele) {
    val client = modele.client ?: return
    val portee = rememberCoroutineScope()
    var autres by remember(client) { mutableStateOf<List<Casquette>>(emptyList()) }
    var enCours by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(client) {
        try {
            autres = Casquettes.autres(client.casquettes())
        } catch (_: ErreurApi) {
            // Facultatif : sans réponse, « Mon compte » reste utilisable et la section n'apparaît pas.
        }
    }
    if (autres.isEmpty()) return
    Titre("Changer d'espace")
    autres.forEach { c ->
        OutlinedButton(
            enabled = !enCours,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("casquette-${c.code}"),
            onClick = {
                portee.launch {
                    enCours = true
                    erreur = null
                    try {
                        client.basculerCasquette(c.code)
                        modele.reprendre()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi) {
                        erreur = e.message
                    } finally {
                        enCours = false
                    }
                }
            },
        ) { Text(Casquettes.action(c)) }
    }
    MessageErreur(erreur)
}
