package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import fr.scolia.mobile.core.ConsignesDuJour
import fr.scolia.mobile.core.ConsignesSante
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.consignesDuJour

/** Déclaration de l'écran « Consignes de santé » (une ligne dans [RegistreEcrans]). */
val ecranConsignesSante = EcranDeclare(ConsignesSante.MODULE) { m, c, _ -> EcranConsignesSante(m, c) }

// « Consignes de santé » (socle 34, SAN-202) : la liste du jour, quoi faire pour chaque élève et où est sa trousse. Le serveur
// juge qui lit quoi et trace chaque lecture ; rien n'est gardé hors ligne.

@Composable
fun EcranConsignesSante(modele: AppModele, c: EtatConnexion.Connecte) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Consignes de santé")
        // Les droits ne servent qu'à proposer les bonnes listes ; le serveur juge chaque lecture.
        Chargeur("consignes-droits", modele::sessionPerdue, {
            Lecture(ConsignesSante.audiences(client.mesDroits(), c.espace.enseigne), false, System.currentTimeMillis())
        }) { listes, _ -> Listes(modele, listes) }
    }
}

@Composable
private fun Listes(modele: AppModele, listes: List<Pair<String, String>>) {
    val client = modele.client!!
    var audience by remember(listes) { mutableStateOf(listes.first().first) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (listes.size > 1) {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listes.forEach { (code, libelle) ->
                    FilterChip(selected = audience == code, onClick = { audience = code }, label = { Text(libelle) },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("consignes-$code"))
                }
            }
        }
        Chargeur("consignes-$audience", modele::sessionPerdue, {
            // Un refus est une réponse : on le dit, sans le présenter comme une panne.
            val liste: ConsignesDuJour? = try { client.consignesDuJour(audience) } catch (e: ErreurApi.Interdit) { null }
            Lecture(liste, false, System.currentTimeMillis())
        }) { liste, _ ->
            if (liste == null) Text(ConsignesSante.REFUS) else ListeConsignes(liste)
        }
    }
}

@Composable
private fun ListeConsignes(liste: ConsignesDuJour) {
    Column {
        ConsignesSante.masques(liste.masques)?.let { Text(it) }
        if (liste.eleves.isEmpty()) Text(ConsignesSante.AUCUNE)
        liste.eleves.forEach { e ->
            val detail = (e.consignes.map { it.libelle } + e.trousses.map(ConsignesSante::trousse)).joinToString("\n")
            Ligne(ConsignesSante.nom(e), detail)
            HorizontalDivider()
        }
    }
}
