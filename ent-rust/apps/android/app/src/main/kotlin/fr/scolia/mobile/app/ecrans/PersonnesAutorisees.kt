package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.core.MODULE_PERSONNES_AUTORISEES
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PersonnesAutorisees
import fr.scolia.mobile.core.contactsEleve

/**
 * Personnes autorisées et contacts d'urgence de l'enfant (socle 4), en lecture seule. Les changements passent par le
 * secrétariat. Aucune lecture ne passe par le cache hors ligne (coordonnées de tiers).
 */
@Composable
fun EcranPersonnesAutorisees(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Personnes autorisées")
        AvecEnfants(modele) { enfant ->
            Chargeur("contacts-${enfant.id}", modele::sessionPerdue, {
                Lecture(PersonnesAutorisees.ordonner(client.contactsEleve(enfant.id)), false, System.currentTimeMillis())
            }) { contacts, _ ->
                if (contacts.isEmpty()) Text("Aucune personne enregistrée pour ${enfant.prenom}.", Modifier.testTag("contacts-vide"))
                contacts.forEach { c ->
                    Ligne(
                        PersonnesAutorisees.nom(c), PersonnesAutorisees.detail(c),
                        droite = PersonnesAutorisees.telephones(c).firstOrNull(),
                        modifier = Modifier.testTag("contact-${c.id}"),
                    )
                    HorizontalDivider()
                }
                Text(PersonnesAutorisees.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** Écran du module (registre). */
val ecranPersonnesAutorisees = EcranDeclare(MODULE_PERSONNES_AUTORISEES) { m, _, _ -> EcranPersonnesAutorisees(m) }
