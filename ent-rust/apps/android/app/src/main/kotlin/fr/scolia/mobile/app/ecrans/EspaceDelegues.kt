package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.EspaceClasse
import fr.scolia.mobile.core.EspaceDelegues
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.dateHeureParis
import fr.scolia.mobile.core.deciderMessageClasse
import fr.scolia.mobile.core.ecrireClasse
import fr.scolia.mobile.core.espacesDelegues

val ecranEspaceDelegues = EcranDeclare(EspaceDelegues.MODULE) { m, _, _ -> EcranEspaceDelegues(m) }

@Composable
fun EcranEspaceDelegues(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Les délégués et leur classe")
        Chargeur("espace-delegues-$version", modele::sessionPerdue, {
            Lecture(modele.client!!.espacesDelegues(), false, System.currentTimeMillis())
        }) { espaces, _ ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (espaces.isEmpty()) Text("Aucune classe pour l'instant.")
                espaces.forEach { e -> Classe(modele, e) { version++ } }
            }
        }
    }
}

@Composable
private fun Classe(modele: AppModele, e: EspaceClasse, fait: () -> Unit) {
    var texte by remember(e.classeId) { mutableStateOf("") }
    Titre("Classe ${e.classe}")
    e.messages.forEach { m ->
        Text("${m.auteur}, le ${dateHeureParis(m.creeLe)}")
        Text(m.texte)
        if (m.enAttente) Text("En attente de validation")
        if (e.peutModerer) {
            if (m.enAttente) {
                BoutonEnvoi(modele, "delegues-valider-${m.id}", "Valider", EspaceDelegues.intentionDecision(m.id, true), "Message validé.") { k ->
                    modele.client!!.deciderMessageClasse(m.id, true, k)
                    fait()
                }
            }
            BoutonEnvoi(modele, "delegues-ecarter-${m.id}", "Écarter", EspaceDelegues.intentionDecision(m.id, false), "Message écarté.") { k ->
                modele.client!!.deciderMessageClasse(m.id, false, k)
                fait()
            }
        }
        HorizontalDivider()
    }
    OutlinedTextField(texte, { texte = it.take(EspaceDelegues.LONGUEUR_MAX) }, label = { Text("Écrire à la classe") },
        modifier = Modifier.fillMaxWidth().testTag("delegues-texte-${e.classeId}"))
    EspaceDelegues.message(texte)?.let { t ->
        BoutonEnvoi(modele, "delegues-envoi-${e.classeId}", "Envoyer", EspaceDelegues.intentionEnvoi(e.classeId, t), "Message envoyé.") { k ->
            modele.client!!.ecrireClasse(e.classeId, t, k)
            texte = ""
            fait()
        }
    }
}
