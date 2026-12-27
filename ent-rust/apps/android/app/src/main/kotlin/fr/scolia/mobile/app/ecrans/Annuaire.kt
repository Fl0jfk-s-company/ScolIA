package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AgentResume
import fr.scolia.mobile.core.Annuaire
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Espace
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.annuaire
import fr.scolia.mobile.core.mesServices
import fr.scolia.mobile.core.presenceMaintenant
import kotlinx.coroutines.launch

/** Déclarations des écrans « Annuaire » et « Mon service » (une ligne chacune dans [RegistreEcrans]). */
val ecranAnnuaire = EcranDeclare(fr.scolia.mobile.core.Annuaire.MODULE) { m, c, _ -> EcranAnnuaire(m, c.espace) }
val ecranMonService = EcranDeclare(fr.scolia.mobile.core.Annuaire.MODULE_SERVICE) { m, _, _ -> EcranMonService(m) }

/**
 * Annuaire interne (personnels, socle 6, lot P12) : retrouver un collègue par son nom ou sa fonction. Jamais de
 * téléphone ; l'adresse e-mail n'est montrée qu'ici (annuaire interne, jamais aux familles ni aux élèves). Chaque
 * lecture passe par le serveur (droit `personnels.annuaire`) ; rien n'est gardé hors ligne.
 */
@Composable
fun EcranAnnuaire(modele: AppModele, espace: Espace) {
    val client = modele.client!!
    var saisie by rememberSaveable { mutableStateOf("") }
    val recherche = Annuaire.recherche(saisie)
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Annuaire")
        OutlinedTextField(
            saisie, { saisie = it.take(Annuaire.RECHERCHE_MAX) },
            label = { Text("Un nom ou une fonction") }, singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("annuaire-recherche"),
        )
        Chargeur(recherche, modele::sessionPerdue, { Lecture(client.annuaire(recherche), false, System.currentTimeMillis()) }) { liste, _ ->
            if (liste.isEmpty()) Text("Aucun collègue ne correspond.")
            liste.forEach { a ->
                Ligne(Annuaire.ligne(a), a.email, modifier = Modifier.heightIn(min = 48.dp).testTag("agent-${a.agentId}"))
                if (Annuaire.presenceDemandable(a, espace)) PresenceCollegue(modele, a)
                HorizontalDivider()
            }
            if (liste.size >= Annuaire.LIMITE) {
                Text("Seuls les ${Annuaire.LIMITE} premiers sont affichés : précisez la recherche.", style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

/** « Est-il là ? » : demandé d'un geste, jamais affiché d'office ; la réponse vient de l'emploi du temps, sans dire où. */
@Composable
private fun PresenceCollegue(modele: AppModele, a: AgentResume) {
    val portee = rememberCoroutineScope()
    var phrase by remember(a.agentId) { mutableStateOf<String?>(null) }
    var enCours by remember(a.agentId) { mutableStateOf(false) }
    val dit = phrase
    if (dit != null) Text(dit, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("presence-${a.agentId}"))
    TextButton(
        enabled = !enCours,
        modifier = Modifier.heightIn(min = 48.dp).semantics { contentDescription = "Est-ce que ${a.nomAffiche} est là en ce moment ?" },
        onClick = {
            portee.launch {
                enCours = true
                try {
                    phrase = Annuaire.phrasePresence(modele.client!!.presenceMaintenant(a.userId!!))
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi) {
                    phrase = e.message
                } finally {
                    enCours = false
                }
            }
        },
    ) { Text(if (dit == null) "Est-ce que cette personne est là ?" else "Vérifier de nouveau") }
}

/** Mon service (personnels, socle 6, lot P12) : mes services de l'année et mes heures attribuées et dues. */
@Composable
fun EcranMonService(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mon service")
        Chargeur(0, modele::sessionPerdue, { Lecture(client.mesServices(), false, System.currentTimeMillis()) }) { m, _ ->
            Text(Annuaire.bilanHeures(m), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(vertical = 4.dp).testTag("service-bilan"))
            if (m.services.isEmpty()) Text("Aucun service enregistré pour vous cette année.")
            m.services.forEach { s ->
                Ligne(Annuaire.ligneService(s), null, modifier = Modifier.heightIn(min = 48.dp))
                HorizontalDivider()
            }
            m.alertes.map { it.code }.distinct().forEach { Text(Annuaire.libelleAlerte(it), style = MaterialTheme.typography.bodySmall) }
        }
    }
}
