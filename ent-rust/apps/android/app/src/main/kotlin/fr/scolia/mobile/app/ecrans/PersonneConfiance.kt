package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Confiance
import fr.scolia.mobile.core.DeleguerConfianceBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PersonnesConfiance
import fr.scolia.mobile.core.ProcheConfiance
import fr.scolia.mobile.core.ouvrirConfiance
import fr.scolia.mobile.core.personnesConfiance
import fr.scolia.mobile.core.retirerConfiance

/** Chez le titulaire, pour un enfant : rien ne s'affiche à qui n'a pas l'autorité (le serveur refuse). */
@Composable
internal fun PersonneDeConfiance(modele: AppModele, eleveId: String) {
    var version by remember(eleveId) { mutableIntStateOf(0) }
    Chargeur("confiance-$eleveId-$version", modele::sessionPerdue, {
        val lu: PersonnesConfiance? = try {
            modele.client!!.personnesConfiance(eleveId)
        } catch (e: ErreurApi.Interdit) {
            null
        } catch (e: ErreurApi.Introuvable) {
            null
        }
        Lecture(lu, false, System.currentTimeMillis())
    }) { p, _ ->
        if (p != null && !Confiance.vide(p)) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Titre("Personne de confiance")
                Text(Confiance.EXPLICATION, style = MaterialTheme.typography.bodySmall)
                p.delegations.forEach { a ->
                    Ligne(Confiance.libelleAcces(a), if (a.natureVisible) "Le type des réunions lui est montré" else null)
                    BoutonEnvoi(modele, "confiance-retrait-${a.id}", "Retirer l'accès de ${a.nom}", Confiance.intentionRetirer(a.id), "Accès retiré.") { k ->
                        modele.client!!.retirerConfiance(a.id, k)
                        version++
                    }
                    HorizontalDivider()
                }
                if (p.active) p.candidats.forEach { c -> Proche(modele, eleveId, c, p.finProposee) { version++ } }
            }
        }
    }
}

@Composable
private fun Proche(modele: AppModele, eleveId: String, c: ProcheConfiance, finProposee: String, fait: () -> Unit) {
    var fin by remember(c.userId) { mutableStateOf(finProposee) }
    var nature by remember(c.userId) { mutableStateOf(false) }
    Text(c.nom, style = MaterialTheme.typography.titleMedium)
    ChampDate("Jusqu'au", fin, "confiance-fin-${c.userId}") { fin = it }
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.heightIn(min = 48.dp)) {
        Checkbox(nature, { nature = it }, Modifier.testTag("confiance-nature-${c.userId}"))
        Text(Confiance.NATURE, style = MaterialTheme.typography.bodySmall)
    }
    BoutonEnvoi(modele, "confiance-ouvrir-${c.userId}", "Lui ouvrir la lecture", Confiance.intentionOuvrir(eleveId, c.userId, fin, nature), "Accès en lecture ouvert.") { k ->
        modele.client!!.ouvrirConfiance(DeleguerConfianceBody(eleveId, c.userId, fin, nature), k)
        fait()
    }
    HorizontalDivider()
}
