package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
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
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ChangementScolarite
import fr.scolia.mobile.core.ContexteChangement
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.OffreChangement
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.contexteChangement
import fr.scolia.mobile.core.demandesChangement
import fr.scolia.mobile.core.deposerChangement
import fr.scolia.mobile.core.retirerChangement

val ecranChangementScolarite = EcranDeclare(ChangementScolarite.MODULE) { m, c, _ -> EcranChangementScolarite(m, c) }

@Composable
fun EcranChangementScolarite(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Changer de classe ou d'option")
        Text("La demande est étudiée par le professeur principal puis décidée par la direction.")
        if (c.espace.profil == Profil.FAMILLE) {
            AvecEnfants(modele) { e -> DossierChangement(modele, e.id) }
        } else {
            c.me.eleveId?.let { DossierChangement(modele, it) } ?: Text("Aucun dossier d'élève n'est rattaché à ce compte.")
        }
    }
}

@Composable
private fun DossierChangement(modele: AppModele, eleveId: String) {
    var version by remember(eleveId) { mutableIntStateOf(0) }
    Chargeur("changement-$eleveId-$version", modele::sessionPerdue, {
        val client = modele.client!!
        val lu = try {
            client.demandesChangement(eleveId) to client.contexteChangement(eleveId)
        } catch (e: ErreurApi.Interdit) {
            null
        } catch (e: ErreurApi.Introuvable) {
            null
        }
        Lecture(lu, false, System.currentTimeMillis())
    }) { lu, _ ->
        if (lu == null) {
            Text("Cette demande n'est pas ouverte sur ce compte.")
        } else {
            val (demandes, contexte) = lu
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                demandes.forEach { d ->
                    Ligne(ChangementScolarite.libelleObjet(d), ChangementScolarite.libelleEtat(d), d.motif)
                    if (d.etat == "deposee") {
                        BoutonEnvoi(modele, "changement-retrait-${d.id}", "Retirer ma demande", ChangementScolarite.intentionRetrait(d.id), "Demande retirée.") { k ->
                            modele.client!!.retirerChangement(d.id, k)
                            version++
                        }
                    }
                    HorizontalDivider()
                }
                if (ChangementScolarite.peutDeposer(demandes)) Formulaire(modele, eleveId, contexte) { version++ }
            }
        }
    }
}

@Composable
private fun Formulaire(modele: AppModele, eleveId: String, contexte: ContexteChangement, fait: () -> Unit) {
    var nature by remember(eleveId) { mutableStateOf("enseignement") }
    var retrait by remember(eleveId) { mutableStateOf<OffreChangement?>(null) }
    var ajout by remember(eleveId) { mutableStateOf<OffreChangement?>(null) }
    var motif by remember(eleveId) { mutableStateOf("") }
    Titre("Nouvelle demande")
    ChoixOffre("Je demande", if (nature == "classe") "un changement de classe" else "un changement d'enseignement", "changement-nature-$eleveId",
        listOf("enseignement" to "un changement d'enseignement", "classe" to "un changement de classe")) { nature = it ?: "enseignement" }
    if (nature == "enseignement") {
        ChoixOffre("Arrêter", retrait?.libelle ?: "Aucun", "changement-arret-$eleveId",
            listOf<Pair<String?, String>>(null to "Aucun") + contexte.suivis.map { it.id to it.libelle }) { id -> retrait = contexte.suivis.firstOrNull { it.id == id } }
        ChoixOffre("Suivre", ajout?.libelle ?: "Aucun", "changement-suivre-$eleveId",
            listOf<Pair<String?, String>>(null to "Aucun") + contexte.offres.map { it.id to it.libelle }) { id -> ajout = contexte.offres.firstOrNull { it.id == id } }
    }
    OutlinedTextField(motif, { motif = it.take(500) }, label = { Text("Pourquoi ce changement ?") },
        modifier = Modifier.fillMaxWidth().testTag("changement-motif-$eleveId"))
    val depot = ChangementScolarite.depot(eleveId, nature, ajout?.id, retrait?.id, motif)
    if (depot != null) {
        BoutonEnvoi(modele, "changement-envoi-$eleveId", "Envoyer la demande", ChangementScolarite.intentionDepot(depot), "Demande envoyée.") { k ->
            modele.client!!.deposerChangement(depot, k)
            fait()
        }
    }
}

@Composable
private fun ChoixOffre(libelle: String, valeur: String, tag: String, options: List<Pair<String?, String>>, surChoix: (String?) -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    Column {
        OutlinedButton(onClick = { ouvert = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag)) {
            Text("$libelle : $valeur")
        }
        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
            options.forEach { (id, nom) -> DropdownMenuItem(text = { Text(nom) }, onClick = { ouvert = false; surChoix(id) }) }
        }
    }
}
