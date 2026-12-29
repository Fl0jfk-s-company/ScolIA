package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals

/** Pièces jointes au cahier de textes (L31 ET8). */
class PieceTravailTest {
    @Test
    fun agenda_avec_piece_et_lecture_par_lien_court() = runTest {
        val s = FauxServeur(mapOf(
            "POST /cahier/pieces/p1/lien" to ReponseHttp(200, """{"url":"/fichiers/jeton","expires_at":1}"""),
            "GET /fichiers/jeton" to ReponseHttp(200, "", octets = byteArrayOf(1, 2, 3)),
        ))
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
        assertEquals(3, c.octetsPieceTravail("p1").size)
        val t = c.decoder(
            """{"id":"t1","pour_le":"2027-01-05","pieces":[{"id":"p1","genre":"ressource","nom":"fiche.pdf","mime_type":"application/pdf","taille_octets":12,"created_at":"2027-01-01T08:00:00Z"}]}""",
            TravailCahier.serializer(),
        )
        assertEquals(listOf("fiche.pdf"), t.pieces.map { it.nom })
    }
}
