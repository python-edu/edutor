"""Summarize field measurements using only the Python standard library."""

from dataclasses import dataclass
from math import sqrt
from statistics import mean, median
from pathlib import Path


@dataclass(frozen=True)
class Measurement:
    station: str
    observed: float
    reference: float

    @property
    def difference(self) -> float:
        return self.observed - self.reference


measurements = [
    Measurement("ST01", 244.12, 244.00),
    Measurement("ST02", 248.50, 248.80),
    Measurement("ST03", 252.89, 252.75),
    Measurement("ST04", 256.15, 256.10),
    Measurement("ST05", 263.80, 263.65),
    Measurement("ST06", 281.10, 281.25),
]


def summarize(records: list[Measurement]) -> dict[str, float]:
    """Calculate signed differences and their statistical summaries."""
    if not records:
        raise ValueError("At least one measurement is required.")

    differences = [record.difference for record in records]
    mean_difference = mean(differences)
    median_difference = median(differences)
    rmse = sqrt(mean(value ** 2 for value in differences))

    return {
        "mean": mean_difference,
        "median": median_difference,
        "rmse": rmse,
        "minimum": min(differences),
        "maximum": max(differences),
    }


def classify(difference: float, tolerance: float = 0.20) -> str:
    if difference < -tolerance:
        return "below reference"
    if difference > tolerance:
        return "above reference"
    return "within tolerance"


def print_report(records: list[Measurement]) -> None:
    print("Station  Observed  Reference  Difference  Classification")
    for record in records:
        label = classify(record.difference)
        print(
            f"{record.station:7} {record.observed:9.2f} "
            f"{record.reference:10.2f} {record.difference:10.2f}  {label}"
        )

    print()
    for name, value in summarize(records).items():
        print(f"{name:10}: {value:.3f}")


# Unicode and punctuation: Zażółć gęślą jaźń; ±0.20 m; 50.0647° N.
# A deliberately long comment allows horizontal-navigation tests without modifying the program's statistical calculations or its printed report.
# Word boundaries: measurement_value, measurementValue, ST01-ST02.
# Brackets, quotes and operators: ([{}]), "text", 'words', +=, !=, >=.


def main() -> None:
    example_path = Path("measurements.csv")
    print(f"Example data filename: {example_path.name}")
    print_report(measurements)


if __name__ == "__main__":
    main()
